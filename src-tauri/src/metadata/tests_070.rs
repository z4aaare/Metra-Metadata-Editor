//! 0.7.0: document metadata and Safe to Share.
use super::{inspect_file, write, FileInspection};
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

fn tmp(name: &str) -> PathBuf { std::env::temp_dir().join(format!("metra070_{}_{name}", std::process::id())) }
fn e(k: &str, v: &str) -> (String, String) { (k.into(), v.into()) }
fn info(p: &PathBuf) -> FileInspection { inspect_file(&p.to_string_lossy()).unwrap() }
fn val(i: &FileInspection, k: &str) -> String { i.fields.iter().find(|f| f.key == k).map(|f| f.value.clone()).unwrap_or_default() }

fn zip_file(name: &str, parts: &[(&str, &str)]) -> PathBuf {
    let p = tmp(name);
    let mut w = ZipWriter::new(fs::File::create(&p).unwrap());
    for (n, text) in parts {
        w.start_file(*n, SimpleFileOptions::default()).unwrap();
        w.write_all(text.as_bytes()).unwrap();
    }
    w.finish().unwrap();
    p
}
fn zip_part(p: &PathBuf, name: &str) -> String {
    let mut z = ZipArchive::new(fs::File::open(p).unwrap()).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn docx_read_edit_strip() {
    let p = zip_file("a.docx", &[
        ("[Content_Types].xml", "<Types></Types>"),
        ("_rels/.rels", "<Relationships></Relationships>"),
        ("word/document.xml", "<w:document>body stays</w:document>"),
        ("docProps/core.xml", r#"<cp:coreProperties xmlns:cp="c" xmlns:dc="d"><dc:title>Old &amp; title</dc:title><dc:creator>Alice</dc:creator></cp:coreProperties>"#),
    ]);
    let i = info(&p);
    assert_eq!(i.properties.detected_format, "Word Document");
    assert_eq!((i.media.as_str(), i.writable, i.can_clear), ("document", true, true));
    assert_eq!(val(&i, "Title"), "Old & title");
    write::save_metadata(&p, &[e("Title", "New <1>"), e("Tags", "a;b"), e("Company", "Acme"), e("Date created", "2026:01:02 03:04:05")], false).unwrap();
    let i = info(&p);
    assert_eq!(val(&i, "Title"), "New <1>");
    assert_eq!(val(&i, "Tags"), "a;b");
    assert_eq!(val(&i, "Company"), "Acme");
    assert_eq!(val(&i, "Date created"), "2026-01-02T03:04:05Z");
    assert_eq!(val(&i, "Authors"), "Alice");
    assert!(zip_part(&p, "[Content_Types].xml").contains("/docProps/app.xml"));
    write::clear_all(&p, false).unwrap();
    let i = info(&p);
    assert!(["Title", "Authors", "Company", "Tags"].iter().all(|k| val(&i, k).is_empty()));
    assert_eq!(zip_part(&p, "word/document.xml"), "<w:document>body stays</w:document>");
    let _ = fs::remove_file(p);
}

#[test]
fn odt_read_edit_strip() {
    let p = zip_file("a.odt", &[
        ("mimetype", "application/vnd.oasis.opendocument.text"),
        ("meta.xml", r#"<office:document-meta><office:meta><meta:initial-creator>Bob</meta:initial-creator><meta:keyword>x</meta:keyword><meta:keyword>y</meta:keyword></office:meta></office:document-meta>"#),
    ]);
    let i = info(&p);
    assert_eq!(i.properties.detected_format, "OpenDocument Text");
    assert_eq!((val(&i, "Authors"), val(&i, "Tags")), ("Bob".into(), "x;y".into()));
    write::save_metadata(&p, &[e("Title", "Halo"), e("Tags", "z")], false).unwrap();
    let i = info(&p);
    assert_eq!((val(&i, "Title"), val(&i, "Tags")), ("Halo".into(), "z".into()));
    write::clear_all(&p, false).unwrap();
    assert!(!zip_part(&p, "meta.xml").contains("Bob"));
    let _ = fs::remove_file(p);
}

fn pdf(name: &str, xref_stream: bool) -> PathBuf {
    let mut b = b"%PDF-1.5\n".to_vec();
    let o1 = b.len();
    b.extend(b"1 0 obj\n<< /Type /Catalog >>\nendobj\n");
    let o2 = b.len();
    b.extend(b"2 0 obj\n<< /Title (Secret \\(v1\\)) /Author <FEFF0041006E006E> /CreationDate (D:20260102030405) >>\nendobj\n");
    let x = b.len();
    if xref_stream {
        b.extend(b"3 0 obj\n<< /Type /XRef /Size 4 /Root 1 0 R /Info 2 0 R /W [1 4 2] /Length 0 >>\nstream\n\nendstream\nendobj\n");
    } else {
        b.extend(format!("xref\n0 3\n0000000000 65535 f \n{o1:010} 00000 n \n{o2:010} 00000 n \ntrailer\n<< /Size 3 /Root 1 0 R /Info 2 0 R >>\n").as_bytes());
    }
    b.extend(format!("startxref\n{x}\n%%EOF\n").as_bytes());
    let p = tmp(name);
    fs::write(&p, b).unwrap();
    p
}
fn has(p: &PathBuf, s: &str) -> bool { fs::read(p).unwrap().windows(s.len()).any(|w| w == s.as_bytes()) }

#[test]
fn pdf_read_edit_strip() {
    for stream in [false, true] {
        let p = pdf(if stream { "s.pdf" } else { "c.pdf" }, stream);
        let i = info(&p);
        assert_eq!((val(&i, "Title"), val(&i, "Authors")), ("Secret (v1)".into(), "Ann".into()));
        assert_eq!(val(&i, "Date created"), "2026:01:02 03:04:05");
        // longer than the old dictionary: appended as an incremental update
        let long = "A much longer replacement title that cannot fit in place at all — ünï";
        write::save_metadata(&p, &[e("Title", long)], false).unwrap();
        let i = info(&p);
        assert_eq!((val(&i, "Title"), val(&i, "Authors")), (long.into(), "Ann".into()));
        assert!(!has(&p, "Secret"), "old value must not stay recoverable");
        write::save_metadata(&p, &[e("Title", "Short")], false).unwrap();
        assert_eq!(val(&info(&p), "Title"), "Short");
        write::clear_all(&p, false).unwrap();
        let i = info(&p);
        assert!(val(&i, "Title").is_empty() && val(&i, "Authors").is_empty());
        assert!(!has(&p, "Short") && !has(&p, "0041006E006E"));
        let _ = fs::remove_file(p);
    }
}

#[test]
fn damaged_and_encrypted_documents_are_refused() {
    let p = tmp("bad.pdf");
    fs::write(&p, b"%PDF-1.7\ngarbage").unwrap();
    let i = info(&p);
    assert!(!i.writable && !i.can_clear);
    assert!(write::clear_all(&p, false).is_err());
    fs::write(&p, b"%PDF-1.7\nxref\ntrailer\n<< /Size 1 /Root 1 0 R /Encrypt 2 0 R >>\nstartxref\n9\n%%EOF").unwrap();
    assert!(!info(&p).writable);
    let _ = fs::remove_file(p);
}

#[test]
fn safe_to_share_keeps_date_only_drops_device_identity() {
    let p = tmp("safe.jpg");
    fs::write(&p, [0xFF, 0xD8, 0xFF, 0xC0, 0, 0x0B, 8, 0, 1, 0, 1, 1, 1, 0x11, 0, 0xFF, 0xD9]).unwrap();
    super::exif_write::write_jpeg_exif(&p, &[
        e("Date taken", "2026:01:02 03:04:05"), e("Camera maker", "MakerX"), e("Camera model", "ModelX"),
        e("Lens model", "LensX"), e("Camera serial number", "SERIAL123"), e("Latitude", "1.5"), e("Longitude", "2.5"),
        e("Copyright", "me"),
    ], false).unwrap();
    let mut data = fs::read(&p).unwrap();
    data.extend(b"APPENDED-VIDEO-WITH-GPS");
    fs::write(&p, data).unwrap();
    write::safe_share(&p).unwrap();
    let i = info(&p);
    assert_eq!(val(&i, "Date taken"), "2026:01:02 03:04:05");
    assert_eq!(val(&i, "Copyright"), "me");
    assert!(i.gps.is_none());
    for s in ["MakerX", "ModelX", "LensX", "SERIAL123", "APPENDED"] { assert!(!has(&p, s), "{s}"); }
    let _ = fs::remove_file(p);
}
