use super::*;
use std::fs;
use std::path::PathBuf;

fn temp_file(name: &str, content: &[u8]) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("metra_test_{}_{}", std::process::id(), name));
    fs::write(&p, content).expect("write temp file");
    p
}

#[test]
fn test_magic_detection() {
    assert_eq!(
        detect_magic(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A], "png").0,
        "PNG Image"
    );
    assert_eq!(detect_magic(&[0xFF, 0xD8, 0xFF, 0xE0], "jpg").0, "JPEG Image");
    assert_eq!(detect_magic(b"%PDF-1.7", "pdf").0, "PDF Document");
    assert_eq!(
        detect_magic(&[0x50, 0x4B, 0x03, 0x04], "apk").0,
        "Android APK Archive"
    );
}

#[test]
fn test_png_text_roundtrip() {
    let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend_from_slice(&13u32.to_be_bytes());
    png.extend_from_slice(b"IHDR");
    png.extend_from_slice(&[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]);
    png.extend_from_slice(&[0, 0, 0, 0]);
    png.extend_from_slice(&0u32.to_be_bytes());
    png.extend_from_slice(b"IEND");
    png.extend_from_slice(&[0xAE, 0x42, 0x60, 0x82]);

    let p = temp_file("sample.png", &png);
    image_meta::write_png_text_metadata(
        &p,
        &[
            ("Author".to_string(), "Metra".to_string()),
            ("Title".to_string(), "Test Image".to_string()),
        ],
        false,
    )
    .expect("write png text");

    let fields = image_meta::read_png_metadata(&p).expect("read png");
    assert!(fields.iter().any(|f| f.key == "Author" && f.value == "Metra"));
    assert!(fields.iter().any(|f| f.key == "Title" && f.value == "Test Image"));
    let _ = fs::remove_file(&p);
}

#[test]
fn test_mp3_id3v1_roundtrip_and_strip() {
    let p = temp_file("sample.mp3", &[0xFF, 0xFB, 0x90, 0x00, 0x00, 0x00]);
    audio_meta::write_mp3_id3v1(
        &p,
        "Track Satu",
        "Artis Uji",
        "Album Uji",
        "2026",
        "Catatan",
        12,
        false,
    )
    .expect("write id3v1");

    let (fields, _) = audio_meta::read_mp3_metadata(&p).expect("read mp3");
    assert!(fields.iter().any(|f| f.key == "Title (ID3v1)" && f.value == "Track Satu"));
    assert!(fields.iter().any(|f| f.key == "Artist (ID3v1)" && f.value == "Artis Uji"));

    audio_meta::strip_mp3_tags(&p, false).expect("strip");
    let data = fs::read(&p).expect("read stripped");
    assert_eq!(data.len(), 6);
    let _ = fs::remove_file(&p);
}


#[test]
fn test_mp3_id3v2_edit_cover_and_audio_preserved() {
    let audio = [0xFF, 0xFB, 0x90, 0x00, 0x11, 0x22];
    let p = temp_file("v2.mp3", &audio);
    let e = |k: &str, v: &str| (k.to_string(), v.to_string());
    let png = [0x89, b'P', b'N', b'G', 1, 2, 3];
    audio_meta::write_mp3_tags(
        &p,
        &[e("Title", "Lagu"), e("Album", "Album Baru"), e("Album artist", "Band"), e("Year", "1999"),
          e("Track", "3/12"), e("Comment", "halo"), e("Lyrics", "la la"), e("Genre", "Rock")],
        Some(png.to_vec()), false, false,
    ).expect("write v2");
    let (fields, _) = audio_meta::read_mp3_metadata(&p).unwrap();
    let get = |k: &str| fields.iter().find(|f| f.key == k).unwrap().value.clone();
    assert_eq!(get("Title"), "Lagu");
    assert_eq!(get("Album"), "Album Baru");
    assert_eq!(get("Album artist"), "Band");
    assert_eq!(get("Year"), "1999");
    assert_eq!(get("Track"), "3/12");
    assert_eq!(get("Comment"), "halo");
    assert_eq!(get("Lyrics"), "la la");
    assert_eq!(get("Genre"), "Rock");
    assert_eq!(audio_meta::read_cover(&p).unwrap().unwrap(), png);
    assert!(fs::read(&p).unwrap().ends_with(&audio), "audio bytes must be untouched");

    audio_meta::write_mp3_tags(&p, &[e("Title", "")], None, true, false).unwrap();
    let (fields, _) = audio_meta::read_mp3_metadata(&p).unwrap();
    assert_eq!(fields.iter().find(|f| f.key == "Title").unwrap().value, "");
    assert_eq!(fields.iter().find(|f| f.key == "Album").unwrap().value, "Album Baru");
    assert!(audio_meta::read_cover(&p).unwrap().is_none());
    assert!(audio_meta::write_mp3_tags(&p, &[e("Year", "abc")], None, false, false).is_err());
    assert!(audio_meta::write_mp3_tags(&p, &[e("Cover", "x")], None, false, false).is_err());
    let _ = fs::remove_file(&p);
}

#[test]
fn test_exposure_display() {
    use crate::metadata::image_meta::fmt_exposure_for_test as f;
    assert_eq!(f(400, 100000), "1/250 sec.");
    assert_eq!(f(1, 43), "1/43 sec.");
    assert_eq!(f(3, 2), "1.5 sec.");
    assert_eq!(f(4, 10), "0.4 sec.");
    assert_eq!(f(2, 1), "2 sec.");
}
