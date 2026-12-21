//! 0.5.0 tests: lofty audio engine, raw tags, MP4 `mvhd` / `©xyz`, ASF / AVI, DNG RGB thumbnails, format detection.
use super::{asf_avi, audio_meta, detect_magic, inspect_file, raw_preview, tiff, video_meta, write};
use std::fs;
use std::path::PathBuf;

fn tmp(name: &str, content: &[u8]) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("metra050_{}_{}", std::process::id(), name));
    fs::write(&p, content).unwrap();
    p
}
fn e(k: &str, v: &str) -> (String, String) { (k.to_string(), v.to_string()) }
fn get(fields: &[super::MetadataField], k: &str) -> String { fields.iter().find(|f| f.key == k).map(|f| f.value.clone()).unwrap_or_default() }

// ---------- fixtures ----------

fn wav() -> Vec<u8> {
    let mut b = b"RIFF".to_vec();
    b.extend(0u32.to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend([1, 0, 1, 0]); // PCM, mono
    b.extend(8000u32.to_le_bytes());
    b.extend(16000u32.to_le_bytes());
    b.extend([2, 0, 16, 0]);
    b.extend(b"data");
    b.extend(8u32.to_le_bytes());
    b.extend([1, 2, 3, 4, 5, 6, 7, 8]);
    let n = (b.len() - 8) as u32;
    b[4..8].copy_from_slice(&n.to_le_bytes());
    b
}

fn aiff() -> Vec<u8> {
    let mut b = b"FORM".to_vec();
    b.extend(0u32.to_be_bytes());
    b.extend(b"AIFFCOMM");
    b.extend(18u32.to_be_bytes());
    b.extend(1u16.to_be_bytes()); // channels
    b.extend(4u32.to_be_bytes()); // frames
    b.extend(16u16.to_be_bytes()); // bits
    b.extend([0x40, 0x0B, 0xFA, 0, 0, 0, 0, 0, 0, 0]); // 8000 Hz as 80-bit float
    b.extend(b"SSND");
    b.extend(16u32.to_be_bytes());
    b.extend([0u8; 8]);
    b.extend([1, 2, 3, 4, 5, 6, 7, 8]);
    let n = (b.len() - 8) as u32;
    b[4..8].copy_from_slice(&n.to_be_bytes());
    b
}

fn flac() -> Vec<u8> {
    let mut b = b"fLaC".to_vec();
    b.extend([0x80, 0, 0, 34]); // last block, STREAMINFO
    let mut si = vec![0u8; 34];
    si[0..2].copy_from_slice(&4096u16.to_be_bytes());
    si[2..4].copy_from_slice(&4096u16.to_be_bytes());
    si[10..13].copy_from_slice(&[0x0B, 0xB8, 0x00]); // 48000 Hz ... filler
    b.extend(si);
    b.extend([0xFF, 0xF8, 1, 2, 3, 4]); // pretend audio frame
    b
}

fn ogg_crc(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &byte in data {
        crc ^= (byte as u32) << 24;
        for _ in 0..8 { crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04C1_1DB7 } else { crc << 1 }; }
    }
    crc
}

fn ogg_page(flags: u8, seq: u32, granule: u64, packets: &[Vec<u8>]) -> Vec<u8> {
    let mut lacing = Vec::new();
    for p in packets {
        let mut n = p.len();
        while n >= 255 { lacing.push(255u8); n -= 255; }
        lacing.push(n as u8);
    }
    let mut b = b"OggS".to_vec();
    b.extend([0, flags]);
    b.extend(granule.to_le_bytes());
    b.extend(7u32.to_le_bytes());
    b.extend(seq.to_le_bytes());
    b.extend([0u8; 4]);
    b.push(lacing.len() as u8);
    b.extend(lacing);
    for p in packets { b.extend(p); }
    let crc = ogg_crc(&b);
    b[22..26].copy_from_slice(&crc.to_le_bytes());
    b
}

fn opus() -> Vec<u8> {
    let mut head = b"OpusHead".to_vec();
    head.extend([1, 2]);
    head.extend(312u16.to_le_bytes());
    head.extend(48000u32.to_le_bytes());
    head.extend([0, 0, 0]);
    let mut tags = b"OpusTags".to_vec();
    tags.extend(4u32.to_le_bytes());
    tags.extend(b"test");
    tags.extend(0u32.to_le_bytes());
    let mut f = ogg_page(2, 0, 0, &[head]);
    f.extend(ogg_page(0, 1, 0, &[tags]));
    f.extend(ogg_page(4, 2, 960, &[vec![0xFC, 1, 2, 3]]));
    f
}

fn vorbis() -> Vec<u8> {
    let mut id = vec![1];
    id.extend(b"vorbis");
    id.extend(0u32.to_le_bytes());
    id.push(2);
    id.extend(44100u32.to_le_bytes());
    id.extend([0u8; 12]);
    id.push(0xB8);
    id.push(1);
    let mut comment = vec![3];
    comment.extend(b"vorbis");
    comment.extend(4u32.to_le_bytes());
    comment.extend(b"test");
    comment.extend(0u32.to_le_bytes());
    comment.push(1);
    let mut setup = vec![5];
    setup.extend(b"vorbis");
    setup.extend([1, 2, 3, 4, 5, 6, 7, 8]);
    let mut f = ogg_page(2, 0, 0, &[id]);
    f.extend(ogg_page(0, 1, 0, &[comment, setup]));
    f.extend(ogg_page(4, 2, 100, &[vec![0, 1, 2, 3]]));
    f
}

fn bx(ty: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut b = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    b.extend(ty);
    b.extend(payload);
    b
}

const SENTINEL: &[u8] = b"SENTINEL-MEDIA-DATA";

/// Minimal MP4 (ftyp + moov + mdat) whose single `stco` entry points at `SENTINEL` inside `mdat`.
fn mp4(brand: &[u8; 4], moov_first: bool, xyz: Option<&str>) -> Vec<u8> {
    let ftyp = bx(b"ftyp", &[brand.as_slice(), &[0, 0, 0, 0], b"isom"].concat());
    let mdat = bx(b"mdat", SENTINEL);
    let build = |chunk_off: u32| {
        let mut mvhd = vec![0u8; 100];
        mvhd[4..8].copy_from_slice(&3_000_000_000u32.to_be_bytes()); // creation
        mvhd[8..12].copy_from_slice(&3_000_000_100u32.to_be_bytes()); // modification
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes()); // timescale
        mvhd[16..20].copy_from_slice(&61_000u32.to_be_bytes()); // duration: 61 s
        let mut tkhd = vec![0u8; 84];
        tkhd[76..80].copy_from_slice(&(1920u32 << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(1080u32 << 16).to_be_bytes());
        let mut stco = vec![0u8; 4];
        stco.extend(1u32.to_be_bytes());
        stco.extend(chunk_off.to_be_bytes());
        let stbl = bx(b"stbl", &bx(b"stco", &stco));
        let trak = bx(b"trak", &[bx(b"tkhd", &tkhd), bx(b"mdia", &bx(b"minf", &stbl))].concat());
        let mut kids = vec![bx(b"mvhd", &mvhd), trak];
        if let Some(x) = xyz {
            let mut p = (x.len() as u16).to_be_bytes().to_vec();
            p.extend(0x15C7u16.to_be_bytes());
            p.extend(x.as_bytes());
            kids.push(bx(b"udta", &bx(&[0xA9, b'x', b'y', b'z'], &p)));
        }
        bx(b"moov", &kids.concat())
    };
    let moov_len = build(0).len();
    if moov_first {
        let off = (ftyp.len() + moov_len + 8) as u32;
        [ftyp, build(off), mdat].concat()
    } else {
        let off = (ftyp.len() + 8) as u32;
        [ftyp, mdat, build(off)].concat()
    }
}

/// Offset stored in the first `stco`, and whether it points at the sentinel.
fn chunk_points_at_sentinel(file: &[u8]) -> bool {
    let i = file.windows(4).position(|w| w == b"stco").expect("stco");
    let off = u32::from_be_bytes(file[i + 12..i + 16].try_into().unwrap()) as usize;
    file.get(off..off + SENTINEL.len()) == Some(SENTINEL)
}

// ---------- audio engine ----------

#[test]
fn lofty_roundtrip_in_every_audio_format() {
    let fixtures: Vec<(&str, Vec<u8>, &str)> = vec![
        ("a.wav", wav(), "WAV Audio"), ("a.aiff", aiff(), "AIFF Audio"), ("a.flac", flac(), "FLAC Audio"),
        ("a.opus", opus(), "Opus Audio"), ("a.ogg", vorbis(), "Ogg Vorbis Audio"), ("a.m4a", mp4(b"M4A ", true, None), "M4A Audio"),
    ];
    for (name, data, fmt) in fixtures {
        let p = tmp(name, &data);
        assert_eq!(write::detect_format(&p).unwrap(), fmt, "{name}");
        let edits = [e("Title", "Lagu"), e("Artist", "Band"), e("Album", "Album"), e("Year", "2026"), e("Track", "3/12"), e("Genre", "Rock"),
                     e("Composer", "Penulis"), e("Conductor", "Dirigen"), e("Mood", "Calm"), e("Comment", "halo"), e("Tags", "a;b")];
        audio_meta::write_audio_tags(&p, &edits, None, false, false).unwrap_or_else(|er| panic!("{name}: {er}"));
        let (fields, _) = audio_meta::read_audio_metadata(&p).unwrap_or_else(|er| panic!("{name}: {er}"));
        for (k, v) in [("Title", "Lagu"), ("Artist", "Band"), ("Album", "Album"), ("Year", "2026"), ("Track", "3/12"), ("Genre", "Rock"),
                       ("Composer", "Penulis"), ("Conductor", "Dirigen"), ("Mood", "Calm"), ("Comment", "halo"), ("Tags", "a;b")] {
            assert_eq!(get(&fields, k), v, "{name}: {k}");
        }
        assert!(write::can_write(fmt) && write::can_clear(fmt), "{name}");
        // clearing a field removes it, the others stay
        audio_meta::write_audio_tags(&p, &[e("Title", "")], None, false, false).unwrap();
        let (fields, _) = audio_meta::read_audio_metadata(&p).unwrap();
        assert_eq!(get(&fields, "Title"), "");
        assert_eq!(get(&fields, "Artist"), "Band", "{name}");
        // remove all, then nothing is left
        audio_meta::strip_audio_tags(&p, false).unwrap_or_else(|er| panic!("{name}: {er}"));
        let (fields, _) = audio_meta::read_audio_metadata(&p).unwrap();
        assert_eq!(get(&fields, "Artist"), "", "{name}");
        let _ = fs::remove_file(&p);
    }
}

#[test]
fn mp3_conductor_mood_rating_tags_and_cover() {
    let audio = [0xFF, 0xFB, 0x90, 0x00, 0x11, 0x22];
    let p = tmp("full.mp3", &audio);
    let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 9, 9, 9];
    audio_meta::write_mp3_tags(&p, &[e("Conductor", "Dirigen"), e("Mood", "Happy"), e("Rating", "4"), e("Tags", "x;y"), e("BPM", "120")], Some(jpeg.to_vec()), false, false).unwrap();
    let (f, _) = audio_meta::read_mp3_metadata(&p).unwrap();
    assert_eq!((get(&f, "Conductor").as_str(), get(&f, "Mood").as_str(), get(&f, "Rating").as_str(), get(&f, "Tags").as_str(), get(&f, "BPM").as_str()), ("Dirigen", "Happy", "4", "x;y", "120"));
    assert_eq!(audio_meta::read_cover(&p).unwrap().unwrap(), jpeg);
    assert!(audio_meta::write_mp3_tags(&p, &[e("Rating", "9")], None, false, false).is_err());
    audio_meta::write_mp3_tags(&p, &[e("Rating", "")], None, true, false).unwrap();
    let (f, _) = audio_meta::read_mp3_metadata(&p).unwrap();
    assert_eq!(get(&f, "Rating"), "");
    assert!(audio_meta::read_cover(&p).unwrap().is_none());
    assert!(fs::read(&p).unwrap().ends_with(&audio));
    assert_eq!(write::media_kind("MP3 Audio"), "audio");
    let _ = fs::remove_file(&p);
}

#[test]
fn flac_cover_is_stored_in_a_picture_block() {
    let p = tmp("cover.flac", &flac());
    let png = [0x89, b'P', b'N', b'G', 1, 2, 3, 4];
    audio_meta::write_audio_tags(&p, &[e("Title", "T")], Some(png.to_vec()), false, false).unwrap();
    assert_eq!(audio_meta::read_cover(&p).unwrap().unwrap(), png);
    audio_meta::write_audio_tags(&p, &[], None, true, false).unwrap();
    assert!(audio_meta::read_cover(&p).unwrap().is_none());
    let _ = fs::remove_file(&p);
}

// ---------- raw tags ----------

#[test]
fn raw_tags_for_txxx_vorbis_and_freeform() {
    for (name, data, kind) in [("r.mp3", [0xFF, 0xFB, 0x90, 0x00, 0x11, 0x22].to_vec(), "TXXX"), ("r.flac", flac(), "Vorbis comment"),
                               ("r.opus", opus(), "Vorbis comment"), ("r.m4a", mp4(b"M4A ", true, None), "Freeform atom")] {
        let p = tmp(name, &data);
        audio_meta::write_audio_tags(&p, &[e("Title", "Keep"), e("Tags", "k1;k2")], None, false, false).unwrap();
        let tags = vec![e("MY_TAG", "waarde"), e("Second Tag", "<script>alert(1)</script>")];
        let tags = if kind == "Vorbis comment" { vec![e("MY_TAG", "waarde"), e("SECOND_TAG", "<script>alert(1)</script>")] } else { tags };
        audio_meta::write_raw(&p, &tags, false, false).unwrap_or_else(|er| panic!("{name}: {er}"));
        let (k, got) = audio_meta::read_raw(&p).unwrap();
        assert_eq!(k, kind);
        assert_eq!(got.len(), 2, "{name}: {got:?}");
        assert!(got.iter().any(|(k, v)| k == "MY_TAG" && v == "waarde"), "{name}");
        assert!(got.iter().any(|(_, v)| v == "<script>alert(1)</script>"), "{name}: values are stored verbatim, the UI escapes them");
        // standard fields and the hidden Tags item are untouched
        let (f, _) = audio_meta::read_audio_metadata(&p).unwrap();
        assert_eq!((get(&f, "Title").as_str(), get(&f, "Tags").as_str()), ("Keep", "k1;k2"), "{name}");
        // edit + delete
        audio_meta::write_raw(&p, &[e("MY_TAG", "nieuw")], false, false).unwrap();
        let (_, got) = audio_meta::read_raw(&p).unwrap();
        assert_eq!(got, vec![e("MY_TAG", "nieuw")], "{name}");
        // rejected input leaves the file alone
        assert!(audio_meta::write_raw(&p, &[e("", "x")], false, false).is_err());
        assert!(audio_meta::write_raw(&p, &[e("KEYWORDS", "x")], false, false).is_err());
        assert!(audio_meta::write_raw(&p, &[e("A", "1"), e("a", "2")], false, false).is_err());
        assert!(audio_meta::write_raw(&p, &[e("BAD\nKEY", "x")], false, false).is_err());
        assert_eq!(audio_meta::read_raw(&p).unwrap().1, vec![e("MY_TAG", "nieuw")], "{name}");
        audio_meta::write_raw(&p, &[], false, false).unwrap();
        assert!(audio_meta::read_raw(&p).unwrap().1.is_empty(), "{name}");
        let _ = fs::remove_file(&p);
    }
    // Vorbis names are ASCII without "=", and standard names belong to Details
    let p = tmp("v.flac", &flac());
    assert!(audio_meta::write_raw(&p, &[e("A=B", "x")], false, false).is_err());
    assert!(audio_meta::write_raw(&p, &[e("TITLE", "x")], false, false).is_err());
    let _ = fs::remove_file(&p);
}

#[test]
fn png_raw_tags_through_save_raw_tags() {
    let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    let mut ihdr = Vec::new();
    ihdr.extend(1u32.to_be_bytes());
    ihdr.extend(1u32.to_be_bytes());
    ihdr.extend([8, 2, 0, 0, 0]);
    let chunk = |ty: &[u8; 4], d: &[u8]| {
        let mut c = (d.len() as u32).to_be_bytes().to_vec();
        c.extend(ty);
        c.extend(d);
        let mut crc = 0xFFFF_FFFFu32;
        for &b in ty.iter().chain(d) { crc ^= b as u32; for _ in 0..8 { crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 }; } }
        c.extend((!crc).to_be_bytes());
        c
    };
    png.extend(chunk(b"IHDR", &ihdr));
    png.extend(chunk(b"IDAT", &[0x78, 0x9C, 0x63, 0x60, 0x60, 0x60, 0, 0, 0, 4, 0, 1]));
    png.extend(chunk(b"IEND", &[]));
    let p = tmp("raw.png", &png);
    write::save_raw_tags(&p, &[e("Recipe", "a"), e("Lens", "b")], false).unwrap();
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(info.raw_kind, "PNG text");
    assert_eq!(info.raw_tags.len(), 2);
    write::save_raw_tags(&p, &[e("Lens", "c")], false).unwrap();
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(info.raw_tags.len(), 1);
    assert_eq!(info.raw_tags[0].value, "c");
    assert!(write::save_raw_tags(&p, &[e("A", "1"), e("a", "2")], false).is_err());
    let _ = fs::remove_file(&p);
}

// ---------- video ----------

#[test]
fn mp4_dates_are_patched_in_place() {
    let data = mp4(b"isom", true, None);
    let p = tmp("d.mp4", &data);
    assert_eq!(write::detect_format(&p).unwrap(), "MP4 Video");
    let (f, _, _) = video_meta::read_video(&p).unwrap();
    assert!(!get(&f, "Media created").is_empty());
    assert_eq!((get(&f, "Duration").as_str(), get(&f, "Dimensions").as_str()), ("1:01", "1920 × 1080"));
    video_meta::write_video(&p, &[e("Media created", "2020:01:02 03:04:05"), e("Media modified", "2021:05:06 07:08:09")], false).unwrap();
    let after = fs::read(&p).unwrap();
    assert_eq!(after.len(), data.len(), "dates are patched without resizing");
    let (f, _, _) = video_meta::read_video(&p).unwrap();
    assert_eq!((get(&f, "Media created").as_str(), get(&f, "Media modified").as_str()), ("2020:01:02 03:04:05", "2021:05:06 07:08:09"));
    assert!(video_meta::write_video(&p, &[e("Media created", "gisteren")], false).is_err());
    let _ = fs::remove_file(&p);
}

#[test]
fn mp4_gps_write_read_remove_keeps_chunk_offsets_valid() {
    for moov_first in [true, false] {
        let p = tmp(&format!("g{moov_first}.mp4"), &mp4(b"isom", moov_first, None));
        assert!(chunk_points_at_sentinel(&fs::read(&p).unwrap()));
        video_meta::write_video(&p, &[e("Latitude", "48.8584"), e("Longitude", "2.2945"), e("Altitude", "35")], false).unwrap();
        let data = fs::read(&p).unwrap();
        assert!(chunk_points_at_sentinel(&data), "moov_first={moov_first}: stco must follow mdat after the moov grew");
        let (f, gps, _) = video_meta::read_video(&p).unwrap();
        let g = gps.expect("gps");
        assert!((g.lat - 48.8584).abs() < 1e-4 && (g.lon - 2.2945).abs() < 1e-4 && g.altitude == Some(35.0));
        assert_eq!(get(&f, "Latitude"), "48.858400");
        assert!(data.windows(8).any(|w| w == b"+48.8584"));
        // southern / western hemispheres
        video_meta::write_video(&p, &[e("Latitude", "-33.8688"), e("Longitude", "-151.2093")], false).unwrap();
        let g = video_meta::read_video(&p).unwrap().1.unwrap();
        assert!((g.lat + 33.8688).abs() < 1e-4 && (g.lon + 151.2093).abs() < 1e-4);
        // remove (the stripGps queue entry)
        write::strip_gps(&p, false).unwrap();
        let data = fs::read(&p).unwrap();
        assert!(chunk_points_at_sentinel(&data), "moov_first={moov_first}: stco after removal");
        assert!(video_meta::read_video(&p).unwrap().1.is_none());
        assert!(!data.windows(4).any(|w| w == [0xA9, b'x', b'y', b'z']));
        assert!(write::can_strip_gps("MP4 Video") && !write::can_strip_gps("MP3 Audio"));
        assert!(video_meta::write_video(&p, &[e("Latitude", "95"), e("Longitude", "1")], false).is_err());
        assert!(video_meta::write_video(&p, &[e("Latitude", "10")], false).is_err(), "latitude alone is rejected");
        let _ = fs::remove_file(&p);
    }
}

#[test]
fn mp4_existing_xyz_is_read_and_tags_survive_all_edits() {
    let p = tmp("x.mov", &mp4(b"qt  ", true, Some("+37.5090-122.3220+012.000/")));
    assert_eq!(write::detect_format(&p).unwrap(), "QuickTime Video");
    let g = video_meta::read_video(&p).unwrap().1.unwrap();
    assert!((g.lat - 37.509).abs() < 1e-6 && (g.lon + 122.322).abs() < 1e-6 && g.altitude == Some(12.0));
    write::save_metadata(&p, &[e("Title", "Clip"), e("Authors", "Ana"), e("Comments", "c"), e("Copyright", "(c)")], false).unwrap();
    video_meta::write_video(&p, &[e("Media created", "2022:02:02 02:02:02"), e("Latitude", "1.5"), e("Longitude", "2.5")], false).unwrap();
    let data = fs::read(&p).unwrap();
    assert!(chunk_points_at_sentinel(&data));
    let (f, gps, _) = video_meta::read_video(&p).unwrap();
    assert_eq!((get(&f, "Title").as_str(), get(&f, "Authors").as_str(), get(&f, "Comments").as_str(), get(&f, "Copyright").as_str()), ("Clip", "Ana", "c", "(c)"));
    assert_eq!(get(&f, "Media created"), "2022:02:02 02:02:02");
    assert!((gps.unwrap().lat - 1.5).abs() < 1e-6);
    // raw freeform atom on a video
    audio_meta::write_raw(&p, &[e("Scene", "7")], true, false).unwrap();
    assert!(chunk_points_at_sentinel(&fs::read(&p).unwrap()));
    assert_eq!(audio_meta::read_raw_video(&p).unwrap().1, vec![e("Scene", "7")]);
    // remove all keeps dates but drops tags and location
    write::clear_all(&p, false).unwrap();
    assert!(chunk_points_at_sentinel(&fs::read(&p).unwrap()));
    let (f, gps, _) = video_meta::read_video(&p).unwrap();
    assert!(gps.is_none() && get(&f, "Title").is_empty());
    assert_eq!(get(&f, "Media created"), "2022:02:02 02:02:02");
    let _ = fs::remove_file(&p);
}

#[test]
fn legacy_formats_are_read_only() {
    for f in ["WMA Audio", "WMV Video", "ASF Media", "AVI Video"] {
        assert!(!write::can_write(f) && !write::can_clear(f), "{f}");
    }
    assert!(write::save_metadata(&tmp("n.avi", &avi()), &[e("Title", "x")], false).is_err());
}

fn avi() -> Vec<u8> {
    let mut avih = vec![0u8; 56];
    avih[0..4].copy_from_slice(&40_000u32.to_le_bytes()); // 25 fps
    avih[16..20].copy_from_slice(&250u32.to_le_bytes()); // 10 s
    avih[32..36].copy_from_slice(&640u32.to_le_bytes());
    avih[36..40].copy_from_slice(&480u32.to_le_bytes());
    let ck = |id: &[u8; 4], d: &[u8]| { let mut c = id.to_vec(); c.extend((d.len() as u32).to_le_bytes()); c.extend(d); if d.len() % 2 == 1 { c.push(0); } c };
    let list = |ty: &[u8; 4], d: &[u8]| { let mut b = b"LIST".to_vec(); b.extend(((d.len() + 4) as u32).to_le_bytes()); b.extend(ty); b.extend(d); b };
    let hdrl = list(b"hdrl", &ck(b"avih", &avih));
    let info = list(b"INFO", &[ck(b"INAM", b"Film\0"), ck(b"IART", b"Regisseur\0"), ck(b"ICRD", b"2019-07-04\0")].concat());
    let movi = list(b"movi", &[0u8; 8]);
    let body = [b"AVI ".to_vec(), hdrl, movi, info].concat();
    let mut f = b"RIFF".to_vec();
    f.extend((body.len() as u32).to_le_bytes());
    f.extend(body);
    f
}

#[test]
fn avi_info_and_header_are_read() {
    let p = tmp("a.avi", &avi());
    assert_eq!(write::detect_format(&p).unwrap(), "AVI Video");
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert!(!info.writable && !info.can_clear && !info.can_strip_gps);
    assert_eq!(info.media, "video");
    let g = |k: &str| get(&info.fields, k);
    assert_eq!((g("Title").as_str(), g("Authors").as_str(), g("Media created").as_str(), g("Dimensions").as_str(), g("Duration").as_str()), ("Film", "Regisseur", "2019-07-04", "640 × 480", "0:10"));
    assert!(info.notes.iter().any(|n| n.starts_with("Read-only")));
    assert!(info.fields.iter().all(|f| !f.editable));
    let _ = fs::remove_file(&p);
}

fn u16s(s: &str) -> Vec<u8> { s.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect() }

fn asf() -> Vec<u8> {
    let obj = |guid: &[u8; 16], d: &[u8]| { let mut o = guid.to_vec(); o.extend(((d.len() + 24) as u64).to_le_bytes()); o.extend(d); o };
    let (title, author, copy, desc) = (u16s("Lagu"), u16s("Penyanyi"), u16s("(c) 2020"), u16s("Catatan"));
    let mut cd = Vec::new();
    for l in [&title, &author, &copy, &desc] { cd.extend((l.len() as u16).to_le_bytes()); }
    cd.extend(0u16.to_le_bytes());
    for s in [&title, &author, &copy, &desc] { cd.extend(s.iter()); }
    let mut ext = 2u16.to_le_bytes().to_vec();
    let n1 = u16s("WM/AlbumTitle"); let v1 = u16s("Album X");
    ext.extend((n1.len() as u16).to_le_bytes()); ext.extend(&n1); ext.extend(0u16.to_le_bytes()); ext.extend((v1.len() as u16).to_le_bytes()); ext.extend(&v1);
    let n2 = u16s("WM/TrackNumber");
    ext.extend((n2.len() as u16).to_le_bytes()); ext.extend(&n2); ext.extend(3u16.to_le_bytes()); ext.extend(4u16.to_le_bytes()); ext.extend(7u32.to_le_bytes());
    let mut fp = vec![0u8; 80];
    fp[24..32].copy_from_slice(&((1_600_000_000u64 + 11_644_473_600) * 10_000_000).to_le_bytes());
    fp[40..48].copy_from_slice(&(125u64 * 10_000_000).to_le_bytes());
    let children = [
        obj(&[0xA1, 0xDC, 0xAB, 0x8C, 0x47, 0xA9, 0xCF, 0x11, 0x8E, 0xE4, 0x00, 0xC0, 0x0C, 0x20, 0x53, 0x65], &fp),
        obj(&[0x33, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11, 0xA6, 0xD9, 0x00, 0xAA, 0x00, 0x62, 0xCE, 0x6C], &cd),
        obj(&[0x40, 0xA4, 0xD0, 0xD2, 0x07, 0xE3, 0xD2, 0x11, 0x97, 0xF0, 0x00, 0xA0, 0xC9, 0x5E, 0xA8, 0x50], &ext),
    ].concat();
    let mut f = asf_avi::ASF_HEADER.to_vec();
    f.extend(((children.len() + 30) as u64).to_le_bytes());
    f.extend(3u32.to_le_bytes());
    f.extend([1, 2]);
    f.extend(children);
    f
}

#[test]
fn wma_metadata_is_read_and_marked_read_only() {
    let p = tmp("s.wma", &asf());
    assert_eq!(write::detect_format(&p).unwrap(), "WMA Audio");
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(info.media, "audio");
    assert!(!info.writable);
    let g = |k: &str| get(&info.fields, k);
    assert_eq!((g("Title").as_str(), g("Artist").as_str(), g("Copyright").as_str(), g("Comment").as_str(), g("Album").as_str(), g("Track").as_str(), g("Duration").as_str()),
               ("Lagu", "Penyanyi", "(c) 2020", "Catatan", "Album X", "7", "2:05"));
    assert_eq!(g("Media created"), "2020:09:13 12:26:40");
    let wmv = tmp("s.wmv", &asf());
    assert_eq!(write::detect_format(&wmv).unwrap(), "WMV Video");
    assert_eq!(get(&inspect_file(&wmv.to_string_lossy()).unwrap().fields, "Authors"), "Penyanyi");
    let _ = (fs::remove_file(&p), fs::remove_file(&wmv));
}

#[test]
fn detection_of_audio_and_video_containers() {
    assert_eq!(detect_magic(&[0xFF, 0xF1, 0x50, 0x80], "aac").0, "AAC Audio");
    assert_eq!(detect_magic(&[0xFF, 0xFB, 0x90, 0x00], "mp3").0, "MP3 Audio");
    assert_eq!(detect_magic(b"ID3\x04\0\0\0\0\0\0", "aac").0, "AAC Audio");
    assert_eq!(detect_magic(&aiff()[..32], "aif").0, "AIFF Audio");
    assert_eq!(detect_magic(&opus()[..60], "opus").0, "Opus Audio");
    assert_eq!(detect_magic(&vorbis()[..60], "ogg").0, "Ogg Vorbis Audio");
    let ftyp = |b: &[u8; 4]| { let mut h = vec![0, 0, 0, 0x18]; h.extend(b"ftyp"); h.extend(b); h.resize(24, 0); h };
    assert_eq!(detect_magic(&ftyp(b"isom"), "mp4").0, "MP4 Video");
    assert_eq!(detect_magic(&ftyp(b"isom"), "m4a").0, "M4A Audio");
    assert_eq!(detect_magic(&ftyp(b"M4A "), "bin").0, "M4A Audio");
    assert_eq!(detect_magic(&ftyp(b"M4V "), "m4v").0, "M4V Video");
    assert_eq!(detect_magic(&ftyp(b"qt  "), "mov").0, "QuickTime Video");
    assert_eq!(detect_magic(&ftyp(b"3gp4"), "3gp").0, "3GP Video");
    assert_eq!(detect_magic(&ftyp(b"heic"), "heic").0, "HEIC Image");
    assert_eq!(write::media_kind("MP4 Video"), "video");
    assert_eq!(write::media_kind("JPEG Image"), "image");
    assert_eq!(write::media_kind("RAW (Adobe/Mobile DNG)"), "image");
    assert_eq!(write::media_kind("PDF Document"), "document");
}

// ---------- DNG RGB thumbnails ----------

/// Little-endian TIFF with IFD0 = an 8-bit RGB image (`w` x `h`) split into `strips` strips, optionally with a SubIFD.
fn rgb_tiff(w: u32, h: u32, strips: u32, compression: u16, bits: [u16; 3]) -> (Vec<u8>, Vec<u8>) {
    let pixels: Vec<u8> = (0..w * h * 3).map(|i| (i * 7 % 251) as u8).collect();
    let rows_per = (h + strips - 1) / strips;
    let (mut offs, mut lens, mut data): (Vec<u32>, Vec<u32>, Vec<u8>) = (Vec::new(), Vec::new(), Vec::new());
    let ifd_len = 2 + 12 * 12 + 4;
    let table_start = 8 + ifd_len as u32;
    let extra = (strips * 8 + 6) as u32;
    let data_start = table_start + extra;
    for s in 0..strips {
        let r0 = s * rows_per;
        let r1 = ((s + 1) * rows_per).min(h);
        let chunk = &pixels[(r0 * w * 3) as usize..(r1 * w * 3) as usize];
        offs.push(data_start + data.len() as u32);
        lens.push(chunk.len() as u32);
        data.extend(chunk);
    }
    let mut f = b"II*\0".to_vec();
    f.extend(8u32.to_le_bytes());
    let ent = |tag: u16, ty: u16, count: u32, val: u32| { let mut e = tag.to_le_bytes().to_vec(); e.extend(ty.to_le_bytes()); e.extend(count.to_le_bytes()); e.extend(val.to_le_bytes()); e };
    let bps_at = table_start + strips * 8;
    let (offs_at, lens_at) = (table_start, table_start + strips * 4);
    let single = |v: Vec<u32>, at: u32| if v.len() == 1 { v[0] } else { at };
    let mut ents = vec![
        ent(0x00FE, 4, 1, 1), ent(0x0100, 4, 1, w), ent(0x0101, 4, 1, h), ent(0x0102, 3, 3, bps_at),
        ent(0x0103, 3, 1, compression as u32), ent(0x0106, 3, 1, 2), ent(0x0111, 4, strips, single(offs.clone(), offs_at)),
        ent(0x0115, 3, 1, 3), ent(0x0116, 4, 1, rows_per), ent(0x0117, 4, strips, single(lens.clone(), lens_at)),
        ent(0x011C, 3, 1, 1), ent(0x0112, 3, 1, 1),
    ];
    ents.sort_by_key(|e| u16::from_le_bytes([e[0], e[1]]));
    f.extend(12u16.to_le_bytes());
    for e in &ents { f.extend(e); }
    f.extend(0u32.to_le_bytes());
    for o in &offs { f.extend(o.to_le_bytes()); }
    for l in &lens { f.extend(l.to_le_bytes()); }
    for b in bits { f.extend(b.to_le_bytes()); }
    assert_eq!(f.len() as u32, data_start, "layout");
    f.extend(data);
    (f, pixels)
}

fn bmp_pixel(bmp: &[u8], x: usize, y: usize) -> [u8; 3] {
    let w = u32::from_le_bytes(bmp[18..22].try_into().unwrap()) as usize;
    let h = u32::from_le_bytes(bmp[22..26].try_into().unwrap()) as usize;
    let row = (w * 3 + 3) & !3;
    let o = 54 + (h - 1 - y) * row + x * 3;
    [bmp[o + 2], bmp[o + 1], bmp[o]] // BGR -> RGB
}

#[test]
fn dng_uncompressed_rgb_thumbnail_single_and_multi_strip() {
    for strips in [1u32, 3, 6] {
        let (file, pixels) = rgb_tiff(8, 6, strips, 1, [8, 8, 8]);
        let p = tmp(&format!("t{strips}.dng"), &file);
        assert_eq!(write::detect_format(&p).unwrap(), "RAW (Adobe/Mobile DNG)");
        let bmp = raw_preview::read_preview(&p, "RAW (Adobe/Mobile DNG)").unwrap().unwrap_or_else(|| panic!("{strips} strips: no preview"));
        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(u32::from_le_bytes(bmp[18..22].try_into().unwrap()), 8);
        assert_eq!(u32::from_le_bytes(bmp[22..26].try_into().unwrap()), 6);
        assert_eq!(u16::from_le_bytes(bmp[28..30].try_into().unwrap()), 24);
        assert_eq!(bmp.len(), 54 + ((8 * 3 + 3) & !3) * 6);
        for (x, y) in [(0usize, 0usize), (7, 0), (3, 3), (7, 5)] {
            let i = (y * 8 + x) * 3;
            assert_eq!(bmp_pixel(&bmp, x, y), [pixels[i], pixels[i + 1], pixels[i + 2]], "{strips} strips ({x},{y})");
        }
        let _ = fs::remove_file(&p);
    }
}

#[test]
fn dng_rgb_thumbnail_rejects_unsupported_layouts() {
    for (comp, bits) in [(7u16, [8u16, 8, 8]), (1, [16, 16, 16]), (5, [8, 8, 8])] {
        let (file, _) = rgb_tiff(4, 4, 1, comp, bits);
        let p = tmp(&format!("bad{comp}{}.dng", bits[0]), &file);
        assert!(tiff::read_embedded_preview(&p).unwrap().is_none(), "compression {comp} bits {bits:?}");
        let _ = fs::remove_file(&p);
    }
}

#[test]
fn large_rgb_thumbnail_is_subsampled_to_stay_light() {
    let (file, _) = rgb_tiff(2000, 40, 4, 1, [8, 8, 8]);
    let p = tmp("wide.dng", &file);
    let bmp = tiff::read_embedded_preview(&p).unwrap().unwrap();
    assert_eq!(u32::from_le_bytes(bmp[18..22].try_into().unwrap()), 1000);
    let _ = fs::remove_file(&p);
}
