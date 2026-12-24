//! 1.0.0 tests: defensive HEIC writing (in place, `mdat` append + `iloc`, strip, refusal).
use super::exif_write::build_exif;
use super::{inspect_file, write, FileInspection};
use std::fs;
use std::path::PathBuf;

fn e(k: &str, v: &str) -> (String, String) { (k.to_string(), v.to_string()) }
fn val(i: &FileInspection, k: &str) -> String { i.fields.iter().find(|f| f.key == k).map(|f| f.value.clone()).unwrap_or_default() }
fn bx(ty: &[u8; 4], p: &[u8]) -> Vec<u8> {
    let mut v = ((p.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend(ty);
    v.extend(p);
    v
}
fn has(d: &[u8], needle: &[u8]) -> bool { d.windows(needle.len()).any(|w| w == needle) }

const PIXELS: &[u8] = b"<coded image bytes>";
const XMP: &str = "<?xpacket begin=\"\"?><x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"r\"><rdf:Description exif:GPSLatitude=\"5,0N\"></rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end=\"w\"?>";

/// ftyp + meta(iinf, iloc) + mdat[pixels, Exif, XMP] (+ `tail`). `method` is the Exif item's construction_method.
fn heic(name: &str, method: u8, tail: &[u8]) -> (PathBuf, Vec<u8>) {
    let tiff = build_exif(None, &[e("Title", "Old title"), e("Camera model", "SECRETCAM"), e("Latitude", "5"), e("Longitude", "6")]).unwrap();
    let mut exif = vec![0, 0, 0, 6];
    exif.extend(b"Exif\0\0");
    exif.extend(&tiff);
    let ftyp = bx(b"ftyp", b"heic\0\0\0\0mif1heic");
    let meta = |base: u32| {
        let infe = |id: u8, ty: &[u8; 4], mime: &[u8]| {
            let mut v = vec![2, 0, 0, 0, 0, id, 0, 0];
            v.extend(ty);
            v.push(0);
            v.extend(mime);
            bx(b"infe", &v)
        };
        let mut iinf = vec![0, 0, 0, 0, 0, 3];
        iinf.extend(infe(1, b"hvc1", b""));
        iinf.extend(infe(2, b"Exif", b""));
        iinf.extend(infe(3, b"mime", b"application/rdf+xml\0"));
        let mut iloc = vec![1, 0, 0, 0, 0x44, 0x00, 0, 3];
        let mut at = base;
        for (id, len, m) in [(1u16, PIXELS.len(), 0u8), (2, exif.len(), method), (3, XMP.len(), 0)] {
            iloc.extend(id.to_be_bytes());
            iloc.extend([0, m, 0, 0, 0, 1]);
            iloc.extend(at.to_be_bytes());
            iloc.extend((len as u32).to_be_bytes());
            at += len as u32;
        }
        let mut m = vec![0, 0, 0, 0];
        m.extend(bx(b"iinf", &iinf));
        m.extend(bx(b"iloc", &iloc));
        bx(b"meta", &m)
    };
    let base = (ftyp.len() + meta(0).len() + 8) as u32;
    let mut d = ftyp.clone();
    d.extend(meta(base));
    d.extend(bx(b"mdat", &[PIXELS, &exif, XMP.as_bytes()].concat()));
    d.extend(tail);
    let mut p = std::env::temp_dir();
    p.push(format!("metra100_{}_{}", std::process::id(), name));
    fs::write(&p, &d).unwrap();
    (p, d)
}
fn info(p: &PathBuf) -> FileInspection { inspect_file(&p.to_string_lossy()).unwrap() }

#[test]
fn heic_is_writable_and_edit_that_fits_stays_in_place() {
    let (p, d) = heic("inplace.heic", 0, &[]);
    let i = info(&p);
    assert!(i.writable && i.can_clear && i.can_strip_gps);
    write::save_metadata(&p, &[e("Title", "New")], false).unwrap();
    let out = fs::read(&p).unwrap();
    assert_eq!(out.len(), d.len(), "same size");
    let mdat = d.windows(4).position(|w| w == b"mdat").unwrap();
    assert_eq!(out[..mdat], d[..mdat], "iloc and every box header untouched");
    assert!(has(&out, PIXELS));
    assert_eq!(val(&info(&p), "Title"), "New");
    assert_eq!(val(&info(&p), "Camera model"), "SECRETCAM");
    let _ = fs::remove_file(&p);
}

#[test]
fn heic_larger_edit_appends_to_mdat_and_repoints_only_exif() {
    let (p, d) = heic("append.heic", 0, &[]);
    let long = "A much longer description ".repeat(20);
    write::save_metadata(&p, &[e("Comments", &long)], false).unwrap();
    let out = fs::read(&p).unwrap();
    assert!(out.len() > d.len());
    let at = |d: &[u8], t: &[u8]| d.windows(4).position(|w| w == t).unwrap();
    let mdat = at(&d, b"mdat") - 4;
    let size = |d: &[u8]| u32::from_be_bytes(d[mdat..mdat + 4].try_into().unwrap()) as usize;
    assert_eq!(size(&out), size(&d) + out.len() - d.len(), "mdat grew by the appended bytes");
    assert_eq!(mdat + size(&out), out.len());
    // iloc entries are 16 bytes each after an 8-byte header: only entry 2 (Exif) may differ.
    let first = at(&d, b"iloc") + 4 + 8;
    assert_eq!(out[first..first + 16], d[first..first + 16]);
    assert_eq!(out[first + 32..first + 48], d[first + 32..first + 48]);
    assert_ne!(out[first + 16..first + 32], d[first + 16..first + 32]);
    assert_eq!(out[..first], d[..first]);
    let i = info(&p);
    assert_eq!(val(&i, "Comments"), long.trim());
    assert_eq!(val(&i, "Title"), "Old title");
    assert!(i.gps.is_some());
    // the old copy is wiped: the camera name is stored once, in the appended block
    assert_eq!(out.windows(9).filter(|w| *w == b"SECRETCAM").count(), 1);
    let _ = fs::remove_file(&p);
}

#[test]
fn heic_strip_gps_clear_and_safe_share() {
    let (p, d) = heic("strip.heic", 0, &[]);
    write::strip_gps(&p, false).unwrap();
    let out = fs::read(&p).unwrap();
    assert_eq!(out.len(), d.len());
    assert!(info(&p).gps.is_none());
    assert!(!has(&out, b"exif:GPS"), "XMP location removed too");
    assert_eq!(val(&info(&p), "Camera model"), "SECRETCAM");

    let (p2, d2) = heic("clear.heic", 0, &[]);
    write::clear_all(&p2, false).unwrap();
    let out = fs::read(&p2).unwrap();
    assert_eq!(out.len(), d2.len());
    assert!(!has(&out, b"SECRETCAM") && !has(&out, b"Old title") && !has(&out, b"xpacket") && has(&out, PIXELS));
    assert!(info(&p2).gps.is_none() && info(&p2).writable);

    let (p3, _) = heic("safe.heic", 0, &[]);
    write::safe_share(&p3).unwrap();
    let out = fs::read(&p3).unwrap();
    assert!(info(&p3).gps.is_none() && !has(&out, b"SECRETCAM") && !has(&out, b"exif:GPS"));
    assert_eq!(val(&info(&p3), "Title"), "Old title");
    for f in [p, p2, p3] { let _ = fs::remove_file(f); }
}

#[test]
fn heic_unsupported_layouts_are_refused_and_left_untouched() {
    let long = [e("Comments", &"x".repeat(600))];
    let refused = |p: &PathBuf, d: &[u8], edits: &[(String, String)]| {
        let err = write::save_metadata(p, edits, false).unwrap_err();
        assert!(err.starts_with("HEIC layout not supported"), "{err}");
        assert_eq!(fs::read(p).unwrap(), d);
        assert!(!super::tmp_path(p).exists());
        let _ = fs::remove_file(p);
    };
    // mdat is not last: a larger item cannot be appended
    let (p, d) = heic("notlast.heic", 0, &bx(b"free", &[0; 4]));
    refused(&p, &d, &long);
    // construction_method 1 (idat)
    let (p, d) = heic("idat.heic", 1, &[]);
    assert!(!info(&p).writable && !info(&p).can_strip_gps);
    refused(&p, &d, &[e("Title", "x")]);
    // embedded sequence / video
    let (p, d) = heic("moov.heic", 0, &bx(b"moov", &[0; 4]));
    refused(&p, &d, &[e("Title", "x")]);
    // bytes after the last box
    let (p, d) = heic("junk.heic", 0, b"xx");
    refused(&p, &d, &[e("Title", "x")]);
}
