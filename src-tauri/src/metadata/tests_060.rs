//! 0.6.0 tests: "Keep when cleaning" for bulk strip, and the flat Batch `.zip`.
use super::{batch_zip, inspect_file, write, FileInspection};
use std::fs;
use std::io::Read;
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("metra060_{}_{}", std::process::id(), name));
    p
}
fn e(k: &str, v: &str) -> (String, String) { (k.to_string(), v.to_string()) }
fn val(i: &FileInspection, k: &str) -> String { i.fields.iter().find(|f| f.key == k).map(|f| f.value.clone()).unwrap_or_default() }
fn keep(g: &[&str]) -> Vec<String> { g.iter().map(|s| s.to_string()).collect() }

/// Sample JPEG (GPS, camera, date) plus every field a keep group protects and a few that must always go.
fn rich_jpeg(name: &str) -> PathBuf {
    let p = tmp(name);
    crate::write_sample_jpeg(&p).unwrap();
    write::save_metadata(&p, &[
        e("Camera serial number", "SN-12345"), e("Lens model", "Metra 50mm"), e("Copyright", "(c) Jane"), e("Authors", "Jane Doe"),
        e("Rating", "4"), e("Tags", "trip;sea"), e("Title", "Drop me"), e("Comments", "drop me too"), e("Program name", "Editor X"),
    ], false).unwrap();
    p
}

#[test]
fn keep_groups_map_to_fields() {
    assert!(write::keep_keys(&keep(&["gps"])).contains(&"Latitude"));
    assert!(write::keep_keys(&keep(&["serial"])).contains(&"Camera serial number"));
    assert!(write::keep_keys(&keep(&["rating"])).contains(&"Tags"));
    assert!(write::keep_keys(&keep(&["bogus"])).is_empty());
}

#[test]
fn clear_keeps_gps_serial_date_copyright_rating_and_tags() {
    let p = rich_jpeg("keep.jpg");
    let before = inspect_file(&p.to_string_lossy()).unwrap();
    assert!(before.gps.is_some());
    let note = write::clear_keep(&p, &keep(&["gps", "serial", "date", "copyright", "rating"])).unwrap();
    let after = inspect_file(&p.to_string_lossy()).unwrap();
    let _ = fs::remove_file(&p);
    assert_eq!(note, "");
    let (b, a) = (before.gps.clone().unwrap(), after.gps.clone().expect("GPS must survive"));
    assert!((a.lat - b.lat).abs() < 1e-3 && (a.lon - b.lon).abs() < 1e-3);
    for k in ["Camera serial number", "Date taken", "Copyright", "Authors", "Rating", "Tags"] {
        assert!(!val(&before, k).is_empty(), "{k} fixture");
        assert_eq!(val(&before, k), val(&after, k), "{k} must be kept");
    }
    // Not in any kept group: gone.
    for k in ["Title", "Comments", "Program name", "Camera model", "Camera maker", "Lens model"] {
        assert!(val(&after, k).is_empty(), "{k} must be removed");
    }
}

#[test]
fn clear_without_keep_removes_everything_and_unkept_groups_go() {
    let p = rich_jpeg("none.jpg");
    write::clear_keep(&p, &[]).unwrap();
    let i = inspect_file(&p.to_string_lossy()).unwrap();
    assert!(i.gps.is_none());
    for k in ["Camera serial number", "Copyright", "Authors", "Rating", "Tags", "Date taken", "Title"] { assert!(val(&i, k).is_empty(), "{k}"); }

    // Keep only the camera group: the camera stays, GPS and copyright are removed.
    let q = rich_jpeg("cam.jpg");
    write::clear_keep(&q, &keep(&["camera"])).unwrap();
    let c = inspect_file(&q.to_string_lossy()).unwrap();
    let _ = fs::remove_file(&p);
    let _ = fs::remove_file(&q);
    assert_eq!(val(&c, "Camera model"), "Sample Camera");
    assert_eq!(val(&c, "Lens model"), "Metra 50mm");
    assert!(c.gps.is_none());
    assert!(val(&c, "Copyright").is_empty() && val(&c, "Camera serial number").is_empty());
}

#[test]
fn batch_process_clears_then_applies_fields() {
    let p = rich_jpeg("proc.jpg");
    write::batch_process_one(&p, &[e("Copyright", "(c) New")], true, &keep(&["gps"])).unwrap();
    let i = inspect_file(&p.to_string_lossy()).unwrap();
    let _ = fs::remove_file(&p);
    assert!(i.gps.is_some());
    assert_eq!(val(&i, "Copyright"), "(c) New");
    assert!(val(&i, "Title").is_empty() && val(&i, "Authors").is_empty());
}

#[test]
fn entry_names_are_sanitised_and_flat() {
    assert_eq!(batch_zip::sanitize_entry("../../etc/passwd"), "passwd");
    assert_eq!(batch_zip::sanitize_entry("C:\\Users\\me\\a b.jpg"), "a b.jpg");
    assert_eq!(batch_zip::sanitize_entry(".."), "file");
    assert_eq!(batch_zip::sanitize_entry("a<b>:c?.png"), "a_b__c_.png");
    assert_eq!(batch_zip::sanitize_entry("  .hidden.jpg. "), "hidden.jpg");
    let long = format!("{}.jpeg", "x".repeat(300));
    let n = batch_zip::sanitize_entry(&long);
    assert_eq!(n.chars().count(), 120);
    assert!(n.ends_with(".jpeg"));
    assert_eq!(batch_zip::zip_file_name("Metra-batch-20261221-1030"), "Metra-batch-20261221-1030.zip");
    assert_eq!(batch_zip::zip_file_name("../x.ZIP"), "x.ZIP");
    assert_eq!(batch_zip::zip_file_name(""), "Metra-batch.zip");
}

#[test]
fn duplicate_names_get_suffixes_and_keep_extensions() {
    let n = batch_zip::unique_names(&["IMG_1_edited.jpg", "IMG_1_edited.jpg", "img_1_edited.JPG", "song_edited.mp3", "x/IMG_1_edited.jpg", "noext", "noext"]);
    assert_eq!(n, ["IMG_1_edited.jpg", "IMG_1_edited_2.jpg", "img_1_edited_3.JPG", "song_edited.mp3", "IMG_1_edited_4.jpg", "noext", "noext_2"]);
}

#[test]
fn zip_is_flat_streamed_and_complete() {
    let a = tmp("za.bin");
    let b = tmp("zb.bin");
    fs::write(&a, b"first file").unwrap();
    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(&b, &big).unwrap();
    let out = tmp("out.zip");
    let names = batch_zip::unique_names(&["../a_edited.jpg", "a_edited.jpg"]);
    batch_zip::write_zip(&[(a.clone(), names[0].clone()), (b.clone(), names[1].clone())], &out).unwrap();

    let mut z = zip::ZipArchive::new(fs::File::open(&out).unwrap()).unwrap();
    assert_eq!(z.len(), 2);
    let got: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
    assert_eq!(got, ["a_edited.jpg", "a_edited_2.jpg"]);
    assert!(got.iter().all(|n| !n.contains('/') && !n.contains('\\') && !n.contains("..")));
    let mut buf = Vec::new();
    z.by_name("a_edited.jpg").unwrap().read_to_end(&mut buf).unwrap();
    assert_eq!(buf, b"first file");
    buf.clear();
    z.by_name("a_edited_2.jpg").unwrap().read_to_end(&mut buf).unwrap();
    assert_eq!(buf, big);
    for f in [a, b, out] { let _ = fs::remove_file(f); }
}

#[test]
fn failed_zip_leaves_no_partial_file() {
    let out = tmp("bad.zip");
    let r = batch_zip::write_zip(&[(tmp("does-not-exist.bin"), "x.bin".into())], &out);
    assert!(r.is_err());
    assert!(!out.exists());
}
