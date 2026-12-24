//! 0.4.0 tests: PNG / WebP / TIFF copy-on-write / XMP / HEIC / JXL, plus round-trip safety.
use super::exif_write::{build_exif, norm_tags};
use super::image_meta::{crc32, exif_xmp_fields};
use super::*;
use std::fs;
use std::path::PathBuf;

fn tmp(name: &str, content: &[u8]) -> PathBuf {
    let mut p = std::env::temp_dir();
    p.push(format!("metra040_{}_{}", std::process::id(), name));
    fs::write(&p, content).unwrap();
    p
}
fn e(k: &str, v: &str) -> (String, String) { (k.to_string(), v.to_string()) }
fn val(info: &FileInspection, k: &str) -> String { info.fields.iter().find(|f| f.key == k).map(|f| f.value.clone()).unwrap_or_default() }

fn png_chunk(ty: &[u8; 4], p: &[u8]) -> Vec<u8> {
    let mut c = ty.to_vec();
    c.extend(p);
    let mut o = (p.len() as u32).to_be_bytes().to_vec();
    o.extend(&c);
    o.extend(crc32(&c).to_be_bytes());
    o
}
fn make_png() -> Vec<u8> {
    let mut d = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    d.extend(png_chunk(b"IHDR", &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0]));
    d.extend(png_chunk(b"pHYs", &[0, 0, 0x0B, 0x13, 0, 0, 0x0B, 0x13, 1]));
    d.extend(png_chunk(b"teSt", b"private-chunk-must-survive"));
    d.extend(png_chunk(b"IDAT", &[1, 2, 3, 4, 5, 6, 7, 8]));
    d.extend(png_chunk(b"IEND", &[]));
    d
}
fn contains(hay: &[u8], needle: &[u8]) -> bool { hay.windows(needle.len()).any(|w| w == needle) }

#[test]
fn tags_are_normalised() {
    assert_eq!(norm_tags(" a; b ;;a;B;c "), "a;b;c");
    assert_eq!(norm_tags(""), "");
}

#[test]
fn orientation_and_rating_sync() {
    let t = build_exif(None, &[e("Orientation", "Rotate 90 CW"), e("Rating", "4")]).unwrap();
    let (f, _) = exif_xmp_fields(Some(&t), None);
    let g = |k: &str| f.iter().find(|x| x.key == k).map(|x| x.value.clone()).unwrap_or_default();
    assert_eq!(g("Orientation"), "Rotate 90 CW");
    assert_eq!(g("Rating"), "4");
    assert_eq!(g("RatingPercent"), "75");
    let t = build_exif(Some(&t), &[e("RatingPercent", "60")]).unwrap();
    let (f, _) = exif_xmp_fields(Some(&t), None);
    assert_eq!(f.iter().find(|x| x.key == "Rating").unwrap().value, "3");
    let t = build_exif(Some(&t), &[e("Rating", "")]).unwrap();
    let (f, _) = exif_xmp_fields(Some(&t), None);
    assert_eq!(f.iter().find(|x| x.key == "Rating").map(|x| x.value.as_str()).unwrap_or(""), "");
    assert!(build_exif(None, &[e("RatingPercent", "101")]).is_err());
    assert!(build_exif(None, &[e("RatingPercent", "x")]).is_err());
    assert!(build_exif(None, &[e("Orientation", "Sideways")]).is_err());
    assert!(build_exif(None, &[e("GPS", "1")]).is_err());
}

#[test]
fn xmp_edit_keeps_unknown_content_and_strips_gps() {
    let src = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"r\"><rdf:Description rdf:about=\"\" xmlns:foo=\"f\" xmlns:exif=\"e\" exif:GPSLatitude=\"1,2N\" foo:keep=\"yes\"><exif:GPSLongitude>3,4E</exif:GPSLongitude><foo:bar>stay</foo:bar></rdf:Description></rdf:RDF></x:xmpmeta>";
    let out = xmp::apply(Some(src), &[e("Title", "A & B <c>"), e("Tags", "x; y")], false).unwrap();
    let r = xmp::read(&out);
    assert!(r.contains(&("Title", "A & B <c>".to_string())));
    assert!(r.contains(&("Tags", "x;y".to_string())));
    assert!(out.contains("foo:keep=\"yes\"") && out.contains("<foo:bar>stay</foo:bar>") && out.contains("exif:GPSLatitude"));
    assert!(out.contains("xmlns:dc="));
    let stripped = xmp::apply(Some(&out), &[], true).unwrap();
    assert!(!stripped.contains("GPSLatitude") && !stripped.contains("GPSLongitude"));
    assert!(stripped.contains("foo:keep=\"yes\"") && stripped.contains("stay"));
    // replace + remove
    let again = xmp::apply(Some(&stripped), &[e("Title", ""), e("Tags", "z")], false).unwrap();
    let r = xmp::read(&again);
    assert!(!r.iter().any(|(k, _)| *k == "Title"));
    assert!(r.contains(&("Tags", "z".to_string())));
    // self-closing Description
    let sc = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"r\"><rdf:Description rdf:about=\"\"/></rdf:RDF></x:xmpmeta>";
    let o = xmp::apply(Some(sc), &[e("Authors", "Ann;Bob")], false).unwrap();
    assert!(xmp::read(&o).contains(&("Authors", "Ann;Bob".to_string())));
    assert!(xmp::apply(None, &[e("Title", "")], false).is_none());
}

#[test]
fn jpeg_xmp_segment_gps_sanitised() {
    let xml = b"<x:xmpmeta><rdf:Description exif:GPSLatitude=\"1\" a:b=\"c\"/></x:xmpmeta>";
    let mut seg = b"http://ns.adobe.com/xap/1.0/\0".to_vec();
    seg.extend(xml);
    let mut d = vec![0xFF, 0xD8, 0xFF, 0xE1];
    d.extend(((seg.len() + 2) as u16).to_be_bytes());
    d.extend(&seg);
    d.extend([0xFF, 0xD9]);
    xmp::sanitize_jpeg_xmp_gps(&mut d);
    assert!(!contains(&d, b"GPSLatitude") && contains(&d, b"a:b=\"c\"") && d.ends_with(&[0xFF, 0xD9]));
    let len = u16::from_be_bytes([d[4], d[5]]) as usize;
    assert_eq!(d.len(), 4 + len + 2);
}

#[test]
fn png_roundtrip_keeps_chunks_and_agrees_across_stores() {
    let orig = make_png();
    let p = tmp("a.png", &orig);
    let edits = vec![
        e("Title", "Sunset"), e("Authors", "Jane"), e("Tags", "sea; sky;sea"), e("Rating", "4"),
        e("Latitude", "10.5"), e("Longitude", "-20.25"), e("Source", "my camera"),
    ];
    write::save_metadata(&p, &edits, false).unwrap();
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(info.properties.detected_format, "PNG Image");
    assert_eq!(val(&info, "Title"), "Sunset");
    assert_eq!(val(&info, "Authors"), "Jane");
    assert_eq!(val(&info, "Tags"), "sea;sky");
    assert_eq!(val(&info, "Rating"), "4");
    assert_eq!(val(&info, "RatingPercent"), "75");
    assert_eq!(val(&info, "Dimensions"), "1 x 1");
    let g = info.gps.expect("gps");
    assert!((g.lat - 10.5).abs() < 1e-4 && (g.lon + 20.25).abs() < 1e-4);
    let custom = info.fields.iter().find(|f| f.key == "Source").unwrap();
    assert!(custom.custom && custom.editable && custom.value == "my camera");
    assert!(info.writable && info.can_strip_gps && info.can_clear);
    // all three stores were written
    let bytes = fs::read(&p).unwrap();
    assert!(contains(&bytes, b"eXIf") && contains(&bytes, b"XML:com.adobe.xmp") && contains(&bytes, b"Title\0Sunset"));
    let (ex, xm) = png::read_xmp_and_exif(&p).unwrap();
    assert!(ex.is_some());
    assert!(xm.unwrap().contains("<dc:subject>"));
    // untouched chunks survive byte for byte
    assert!(contains(&bytes, &png_chunk(b"teSt", b"private-chunk-must-survive")));
    assert!(contains(&bytes, &png_chunk(b"pHYs", &[0, 0, 0x0B, 0x13, 0, 0, 0x0B, 0x13, 1])));
    assert!(contains(&bytes, &png_chunk(b"IDAT", &[1, 2, 3, 4, 5, 6, 7, 8])));
    // metadata sits before IDAT
    let idat = bytes.windows(4).position(|w| w == b"IDAT").unwrap();
    assert!(bytes.windows(4).position(|w| w == b"eXIf").unwrap() < idat);

    // remove location only
    write::strip_gps(&p, false).unwrap();
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert!(info.gps.is_none());
    assert_eq!(val(&info, "Title"), "Sunset");
    assert_eq!(val(&info, "Tags"), "sea;sky");
    assert!(!info.fields.iter().any(|f| f.key == "Latitude" && !f.value.is_empty()));

    // clear a field everywhere, remove a custom key
    write::save_metadata(&p, &[e("Title", ""), e("Source", "")], false).unwrap();
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(val(&info, "Title"), "");
    assert!(!info.fields.iter().any(|f| f.key == "Source"));
    assert_eq!(val(&info, "Authors"), "Jane");

    // invalid input is rejected and leaves the file untouched
    let before = fs::read(&p).unwrap();
    assert!(write::save_metadata(&p, &[e("Rating", "9")], false).is_err());
    assert!(write::save_metadata(&p, &[e("bad\0key", "x")], false).is_err());
    assert!(write::save_metadata(&p, &[e(" lead", "x")], false).is_err());
    assert_eq!(fs::read(&p).unwrap(), before);

    // remove everything
    write::clear_all(&p, false).unwrap();
    let bytes = fs::read(&p).unwrap();
    assert!(!contains(&bytes, b"eXIf") && !contains(&bytes, b"tEXt") && !contains(&bytes, b"iTXt"));
    assert!(contains(&bytes, &png_chunk(b"IDAT", &[1, 2, 3, 4, 5, 6, 7, 8])));
    let _ = fs::remove_file(&p);
}

#[test]
fn png_unicode_text_goes_to_itxt() {
    let p = tmp("u.png", &make_png());
    write::save_metadata(&p, &[e("Note", "café ☕")], false).unwrap();
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(val(&info, "Note"), "café ☕");
    let _ = fs::remove_file(&p);
}

fn riff_chunk(id: &[u8; 4], p: &[u8]) -> Vec<u8> {
    let mut v = id.to_vec();
    v.extend((p.len() as u32).to_le_bytes());
    v.extend(p);
    if p.len() % 2 == 1 { v.push(0); }
    v
}
fn make_webp() -> Vec<u8> {
    let bits: u32 = 1 | (2 << 14); // 2 x 3
    let mut vp8l = vec![0x2F];
    vp8l.extend(bits.to_le_bytes());
    vp8l.extend([9, 8, 7]);
    let mut body = b"WEBP".to_vec();
    body.extend(riff_chunk(b"VP8L", &vp8l));
    let mut d = b"RIFF".to_vec();
    d.extend((body.len() as u32).to_le_bytes());
    d.extend(body);
    d
}

#[test]
fn webp_roundtrip() {
    let p = tmp("a.webp", &make_webp());
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(info.properties.detected_format, "WebP Image");
    assert_eq!(val(&info, "Dimensions"), "2 x 3");
    write::save_metadata(&p, &[e("Title", "Pic"), e("Tags", "a;b"), e("Latitude", "1"), e("Longitude", "2"), e("Orientation", "Rotate 180")], false).unwrap();
    let d = fs::read(&p).unwrap();
    assert_eq!(&d[12..16], b"VP8X");
    assert_eq!(d[20] & 0x0C, 0x0C); // EXIF + XMP flags
    assert_eq!(&d[24..27], &[1, 0, 0]); // canvas width-1
    assert_eq!(&d[27..30], &[2, 0, 0]); // canvas height-1
    assert_eq!(u32::from_le_bytes([d[4], d[5], d[6], d[7]]) as usize, d.len() - 8);
    assert!(contains(&d, &riff_chunk(b"VP8L", &{ let mut v = vec![0x2F]; v.extend((1u32 | (2 << 14)).to_le_bytes()); v.extend([9, 8, 7]); v })));
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(val(&info, "Title"), "Pic");
    assert_eq!(val(&info, "Tags"), "a;b");
    assert_eq!(val(&info, "Orientation"), "Rotate 180");
    assert!(info.gps.is_some());
    write::strip_gps(&p, false).unwrap();
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert!(info.gps.is_none());
    assert_eq!(val(&info, "Title"), "Pic");
    assert!(write::save_metadata(&p, &[e("Custom", "x")], false).is_err());
    write::clear_all(&p, false).unwrap();
    let d = fs::read(&p).unwrap();
    assert!(!contains(&d, b"EXIF") && !contains(&d, b"XMP "));
    assert_eq!(d[20] & 0x0C, 0);
    let _ = fs::remove_file(&p);
}

/// Classic TIFF with image data, an Exif IFD (ISO) and a MakerNote blob. Returns (file, maker note offset).
fn make_tiff(le: bool) -> (Vec<u8>, usize) {
    let w16 = |v: u16| if le { v.to_le_bytes() } else { v.to_be_bytes() };
    let w32 = |v: u32| if le { v.to_le_bytes() } else { v.to_be_bytes() };
    let mut d: Vec<u8> = if le { b"II".to_vec() } else { b"MM".to_vec() };
    d.extend(w16(42));
    d.extend(w32(8));
    let entry = |tag: u16, ty: u16, count: u32, v: [u8; 4]| { let mut e = w16(tag).to_vec(); e.extend(w16(ty)); e.extend(w32(count)); e.extend(v); e };
    // layout: IFD0 at 8 (5 entries = 2+60+4 = 66 bytes), then data
    let ifd0_len = 2 + 5 * 12 + 4;
    let make_off = 8 + ifd0_len; // "Canon\0"
    let strip_off = make_off + 6 + 0; // 16 bytes image data
    let exif_off = strip_off + 16 + 0;
    let exif_len = 2 + 2 * 12 + 4;
    let mn_off = exif_off + exif_len; // 16-byte maker note
    d.extend(w16(5));
    d.extend(entry(0x010F, 2, 6, w32(make_off as u32)));
    d.extend(entry(0x0111, 4, 1, w32(strip_off as u32)));
    d.extend(entry(0x0117, 4, 1, w32(16)));
    d.extend(entry(0x0100, 4, 1, w32(4)));
    d.extend(entry(0x8769, 4, 1, w32(exif_off as u32)));
    d.extend(w32(0));
    assert_eq!(d.len(), 8 + ifd0_len);
    d.extend(b"Canon\0");
    d.extend((0u8..16).map(|i| 0xA0 + i));
    d.extend(w16(2));
    let mut iso = w16(100).to_vec();
    iso.extend([0, 0]);
    d.extend(entry(0x8827, 3, 1, iso.try_into().unwrap()));
    d.extend(entry(0x927C, 7, 16, w32(mn_off as u32)));
    d.extend(w32(0));
    assert_eq!(d.len(), mn_off);
    d.extend((0u8..16).map(|i| 0x50 + i));
    (d, mn_off)
}

fn tiff_case(le: bool) {
    let (orig, mn) = make_tiff(le);
    let p = tmp(if le { "le.tif" } else { "be.tif" }, &orig);
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(info.properties.detected_format, "TIFF / RAW Image");
    assert_eq!(val(&info, "Camera maker"), "Canon");
    assert!(info.writable && info.can_strip_gps && !info.can_clear);

    let edits = [e("Title", "Scan 1"), e("Tags", "a; b"), e("Latitude", "10.5"), e("Longitude", "20.5"), e("Camera model", "X1"), e("Orientation", "Rotate 90 CW")];
    write::save_metadata(&p, &edits, false).unwrap();
    let after = fs::read(&p).unwrap();
    // copy-on-write: everything that existed stays byte-identical except the 4-byte IFD0 pointer
    assert_eq!(&after[..4], &orig[..4]);
    assert_eq!(&after[8..orig.len()], &orig[8..]);
    assert_ne!(&after[4..8], &orig[4..8]);
    assert!(after.len() > orig.len());
    assert_eq!(&after[mn..mn + 16], &orig[mn..mn + 16]); // MakerNote did not move or change
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(val(&info, "Title"), "Scan 1");
    assert_eq!(val(&info, "Tags"), "a;b");
    assert_eq!(val(&info, "Camera model"), "X1");
    assert_eq!(val(&info, "Camera maker"), "Canon"); // untouched tag survives
    assert_eq!(val(&info, "Orientation"), "Rotate 90 CW");
    assert!(val(&info, "ISO speed").contains("100"));
    let g = info.gps.expect("gps");
    assert!((g.lat - 10.5).abs() < 1e-4 && (g.lon - 20.5).abs() < 1e-4);

    // second edit appends again and keeps the original region intact; strip location only
    let mid = fs::read(&p).unwrap();
    write::strip_gps(&p, false).unwrap();
    let last = fs::read(&p).unwrap();
    assert_eq!(&last[8..mid.len()], &mid[8..]);
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert!(info.gps.is_none());
    assert_eq!(val(&info, "Title"), "Scan 1");
    assert!(write::save_metadata(&p, &[e("Rating", "9")], false).is_err());
    assert!(write::save_metadata(&p, &[e("Width", "9")], false).is_err());
    let _ = fs::remove_file(&p);
}
#[test] fn tiff_copy_on_write_little_endian() { tiff_case(true); }
#[test] fn tiff_copy_on_write_big_endian() { tiff_case(false); }

#[test]
fn raw_magics_detected() {
    assert_eq!(detect_magic(b"IIRO\x08\0\0\0", "orf").0, "RAW (Olympus ORF)");
    assert_eq!(detect_magic(&[0x49, 0x49, 0x55, 0x00, 8, 0, 0, 0], "rw2").0, "RAW (Panasonic RW2)");
    let mut heic = vec![0, 0, 0, 24];
    heic.extend(b"ftypheic");
    assert_eq!(detect_magic(&heic, "heic").0, "HEIC Image");
    let mut avif = vec![0, 0, 0, 24];
    avif.extend(b"ftypavif");
    assert_eq!(detect_magic(&avif, "avif").0, "AVIF Image");
    assert_eq!(detect_magic(&[0xFF, 0x0A, 0, 0], "jxl").0, "JPEG XL Image");
    assert_eq!(detect_magic(&[0, 0, 0, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A], "jxl").0, "JPEG XL Image");
}

fn bx(ty: &[u8; 4], p: &[u8]) -> Vec<u8> {
    let mut v = ((p.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend(ty);
    v.extend(p);
    v
}

#[test]
fn avif_exif_is_read_and_read_only() {
    let tiff = build_exif(None, &[e("Title", "Heif title"), e("Camera model", "Phone"), e("Latitude", "5"), e("Longitude", "6")]).unwrap();
    let mut payload = vec![0, 0, 0, 0];
    payload.extend(&tiff);
    let ftyp = bx(b"ftyp", b"avif\0\0\0\0mif1");
    let build_meta = |off: u32| {
        let mut infe = vec![2, 0, 0, 0, 0, 1, 0, 0];
        infe.extend(b"Exif");
        infe.push(0);
        let mut iinf = vec![0, 0, 0, 0, 0, 1];
        iinf.extend(bx(b"infe", &infe));
        let mut iloc = vec![0, 0, 0, 0, 0x44, 0x00, 0, 1, 0, 1, 0, 0, 0, 1];
        iloc.extend(off.to_be_bytes());
        iloc.extend((payload.len() as u32).to_be_bytes());
        let mut meta = vec![0, 0, 0, 0];
        meta.extend(bx(b"iinf", &iinf));
        meta.extend(bx(b"iloc", &iloc));
        bx(b"meta", &meta)
    };
    let meta_len = build_meta(0).len();
    let off = (ftyp.len() + meta_len + 8) as u32; // mdat payload start
    let mut d = ftyp;
    d.extend(build_meta(off));
    d.extend(bx(b"mdat", &payload));
    let p = tmp("a.avif", &d);
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(info.properties.detected_format, "AVIF Image");
    assert_eq!(val(&info, "Title"), "Heif title");
    assert_eq!(val(&info, "Camera model"), "Phone");
    assert!(info.gps.is_some());
    assert!(!info.writable && !info.can_strip_gps);
    assert!(info.fields.iter().all(|f| !f.editable));
    assert!(write::save_metadata(&p, &[e("Title", "x")], false).is_err());
    assert_eq!(fs::read(&p).unwrap(), d); // never touched
    let _ = fs::remove_file(&p);
}

#[test]
fn jxl_exif_box_is_read() {
    let tiff = build_exif(None, &[e("Authors", "Jx")]).unwrap();
    let mut ex = vec![0, 0, 0, 0];
    ex.extend(tiff);
    let mut d = vec![0, 0, 0, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A];
    d.extend(bx(b"ftyp", b"jxl \0\0\0\0jxl "));
    d.extend(bx(b"Exif", &ex));
    d.extend(bx(b"jxlc", &[0xFF, 0x0A, 1, 2, 3]));
    let p = tmp("a.jxl", &d);
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    assert_eq!(info.properties.detected_format, "JPEG XL Image");
    assert_eq!(val(&info, "Authors"), "Jx");
    assert!(!info.writable);
    let _ = fs::remove_file(&p);
}

#[test]
fn registry_kinds_and_ids() {
    let t = build_exif(None, &[e("Orientation", "Normal"), e("Tags", "a"), e("Rating", "2"), e("Date taken", "2026-01-02T03:04:05"), e("Latitude", "1"), e("Longitude", "1"), e("ISO speed", "200")]).unwrap();
    let p = tmp("k.png", &make_png());
    let _ = t;
    write::save_metadata(&p, &[e("Orientation", "Normal"), e("Tags", "a"), e("Rating", "2"), e("Date taken", "2026-01-02T03:04:05"), e("Latitude", "1"), e("Longitude", "1"), e("ISO speed", "200"), e("Title", "t")], false).unwrap();
    let info = inspect_file(&p.to_string_lossy()).unwrap();
    let kind = |k: &str| info.fields.iter().find(|f| f.key == k).unwrap().kind;
    use registry::Kind::*;
    assert_eq!(kind("Orientation"), Enum);
    assert_eq!(kind("Tags"), Tags);
    assert_eq!(kind("Rating"), Rating);
    assert_eq!(kind("Date taken"), Date);
    assert_eq!(kind("Latitude"), Coordinate);
    assert_eq!(kind("ISO speed"), Number);
    assert_eq!(kind("Title"), Text);
    let o = info.fields.iter().find(|f| f.key == "Orientation").unwrap();
    assert_eq!(o.id, "System.Photo.Orientation");
    assert!(o.options.iter().any(|x| x == "Rotate 90 CW"));
    assert_eq!(info.fields.iter().find(|f| f.key == "Tags").unwrap().id, "System.Keywords");
    let _ = fs::remove_file(&p);
}
