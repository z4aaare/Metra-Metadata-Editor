//! 0.7.0: document metadata (OOXML, OpenDocument, PDF Info) without an XML or PDF crate.
//! Removal always overwrites or drops the old bytes, so "removed" values are not left recoverable in the file.
//! shortcut: author names inside comments / tracked changes, and EXIF inside embedded pictures, are not touched;
//! PDFs that keep Info or XMP compressed are read-only. Use a full document library if that ever matters.
use super::exif_write::norm_tags;
use super::{create_backup, MetadataField};
use std::fs::{self, File};
use std::io::{Cursor, Read, Write};
use std::ops::Range;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const BROKEN: &str = "This document is damaged or not supported";
const MAX_PART: u64 = 4 * 1024 * 1024;
const MAX_PDF: u64 = 128 * 1024 * 1024;

const KINDS: [(&str, &str, &str); 6] = [
    ("docx", "Word Document", "application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
    ("xlsx", "Excel Spreadsheet", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    ("pptx", "PowerPoint Presentation", "application/vnd.openxmlformats-officedocument.presentationml.presentation"),
    ("odt", "OpenDocument Text", "application/vnd.oasis.opendocument.text"),
    ("ods", "OpenDocument Spreadsheet", "application/vnd.oasis.opendocument.spreadsheet"),
    ("odp", "OpenDocument Presentation", "application/vnd.oasis.opendocument.presentation"),
];

fn is_ooxml(fmt: &str) -> bool { matches!(fmt, "Word Document" | "Excel Spreadsheet" | "PowerPoint Presentation") }
pub fn is_document(fmt: &str) -> bool { fmt == "PDF Document" || KINDS.iter().any(|k| k.1 == fmt) }

/// Tells an office document apart from a plain ZIP by its content (picked files often have no extension).
pub fn sniff_zip(path: &Path) -> Option<(&'static str, &'static str)> {
    let mut z = ZipArchive::new(File::open(path).ok()?).ok()?;
    let ext = if z.by_name("word/document.xml").is_ok() {
        "docx"
    } else if z.by_name("xl/workbook.xml").is_ok() {
        "xlsx"
    } else if z.by_name("ppt/presentation.xml").is_ok() {
        "pptx"
    } else {
        let mime = part(&mut z, "mimetype").ok()??;
        KINDS[3..].iter().find(|k| k.2 == mime.trim())?.0
    };
    KINDS.iter().find(|k| k.0 == ext).map(|k| (k.1, k.2))
}

fn field(key: &str, value: String, category: &str, editable: bool) -> MetadataField {
    MetadataField { key: key.into(), value, category: category.into(), editable, ..Default::default() }
}

// ---------- tiny XML helpers (match by local name, any prefix) ----------

struct El { whole: Range<usize>, inner: Range<usize> }

fn elements(x: &str, local: &str) -> Vec<El> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = x[i..].find('<') {
        let st = i + p;
        let rest = &x[st + 1..];
        if rest.starts_with("!--") {
            i = x[st..].find("-->").map_or(x.len(), |e| st + e + 3);
            continue;
        }
        let Some(gt) = x[st..].find('>').map(|e| st + e) else { break };
        i = gt + 1;
        if rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('!') { continue; }
        let name: &str = rest.split(|c: char| c.is_whitespace() || c == '/' || c == '>').next().unwrap_or("");
        if name.rsplit(':').next() != Some(local) { continue; }
        if x[..gt].ends_with('/') {
            out.push(El { whole: st..gt + 1, inner: gt + 1..gt + 1 });
        } else if let Some(c) = x[gt + 1..].find(&format!("</{name}>")) {
            let ce = gt + 1 + c;
            i = ce + name.len() + 3;
            out.push(El { whole: st..i, inner: gt + 1..ce });
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(e) = rest.find(';').filter(|e| *e <= 10) else { out.push('&'); rest = &rest[1..]; continue };
        let ent = &rest[1..e];
        let c = match ent {
            "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''),
            _ => ent.strip_prefix("#x").and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok())).and_then(char::from_u32),
        };
        match c { Some(c) => out.push(c), None => out.push_str(&rest[..=e]) }
        rest = &rest[e + 1..];
    }
    out.push_str(rest);
    out
}

fn escape(s: &str) -> String {
    s.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn texts(x: &str, local: &str) -> Vec<String> {
    elements(x, local).into_iter().map(|e| unescape(x[e.inner].trim())).filter(|s| !s.is_empty()).collect()
}

/// Replaces every `local` element with `new` (already serialized), or inserts before `parent`'s end.
fn put(x: &mut String, local: &str, parent: &str, new: &str) -> Result<(), String> {
    for e in elements(x, local).into_iter().rev() { x.replace_range(e.whole, ""); }
    if new.is_empty() { return Ok(()); }
    let p = elements(x, parent).into_iter().next().ok_or(BROKEN)?;
    if p.inner.is_empty() && x[p.whole.clone()].ends_with("/>") {
        let tag = x[p.whole.start + 1..p.whole.end - 2].to_string();
        let name = tag.split_whitespace().next().unwrap_or("").to_string();
        x.replace_range(p.whole, &format!("<{tag}>{new}</{name}>"));
    } else {
        x.insert_str(p.inner.end, new);
    }
    Ok(())
}

// ---------- OOXML / ODF ----------

const DC: &str = "http://purl.org/dc/elements/1.1/";
const CP: &str = "http://schemas.openxmlformats.org/package/2006/metadata/core-properties";
const DCT: &str = "http://purl.org/dc/terms/";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
const APP: &str = "http://schemas.openxmlformats.org/officeDocument/2006/extended-properties";
const META: &str = "urn:oasis:names:tc:opendocument:xmlns:meta:1.0";
const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";

/// (field key, part index, element local name, prefix, namespace)
type Spec = (&'static str, usize, &'static str, &'static str, &'static str);
const OOXML_PARTS: [&str; 2] = ["docProps/core.xml", "docProps/app.xml"];
const OOXML: &[Spec] = &[
    ("Title", 0, "title", "dc", DC), ("Subject", 0, "subject", "dc", DC), ("Authors", 0, "creator", "dc", DC),
    ("Tags", 0, "keywords", "cp", CP), ("Comments", 0, "description", "dc", DC),
    ("Last modified by", 0, "lastModifiedBy", "cp", CP),
    ("Date created", 0, "created", "dcterms", DCT), ("Date modified", 0, "modified", "dcterms", DCT),
    ("Company", 1, "Company", "", APP), ("Manager", 1, "Manager", "", APP), ("Program name", 1, "Application", "", APP),
];
const ODF: &[Spec] = &[
    ("Title", 0, "title", "dc", DC), ("Subject", 0, "subject", "dc", DC), ("Authors", 0, "initial-creator", "meta", META),
    ("Tags", 0, "keyword", "meta", META), ("Comments", 0, "description", "dc", DC),
    ("Last modified by", 0, "creator", "dc", DC),
    ("Date created", 0, "creation-date", "meta", META), ("Date modified", 0, "date", "dc", DC),
    ("Program name", 0, "generator", "meta", META),
];

fn parts(fmt: &str) -> (&'static [&'static str], &'static [Spec]) {
    if is_ooxml(fmt) { (&OOXML_PARTS, OOXML) } else { (&["meta.xml"], ODF) }
}

fn open_zip(path: &Path) -> Result<ZipArchive<File>, String> {
    ZipArchive::new(File::open(path).map_err(|e| format!("Could not open file: {e}"))?).map_err(|_| BROKEN.into())
}

fn part<R: Read + std::io::Seek>(z: &mut ZipArchive<R>, name: &str) -> Result<Option<String>, String> {
    let f = match z.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err(BROKEN.into()), // also covers encrypted entries
    };
    let mut s = String::new();
    f.take(MAX_PART + 1).read_to_string(&mut s).map_err(|_| BROKEN)?;
    if s.len() as u64 > MAX_PART { return Err(BROKEN.into()); }
    Ok(Some(s))
}

fn read_office(path: &Path, fmt: &str) -> Result<(Vec<MetadataField>, Vec<String>, bool), String> {
    let mut z = open_zip(path)?;
    let signed = z.file_names().any(|n| n.starts_with("_xmlsignatures/") || n == "META-INF/documentsignatures.xml");
    let (names, specs) = parts(fmt);
    let docs = names.iter().map(|n| part(&mut z, n).map(Option::unwrap_or_default)).collect::<Result<Vec<_>, _>>()?;
    let mut fields: Vec<MetadataField> = specs.iter().map(|&(key, p, local, ..)| {
        let v = texts(&docs[p], local).join(";");
        let v = if key == "Tags" { norm_tags(&v.replace(',', ";")) } else { v };
        let cat = if matches!(key, "Title" | "Subject" | "Tags" | "Comments") { "Description" } else { "Origin" };
        field(key, v, cat, !signed)
    }).collect();
    for (p, local, key) in [(0usize, "revision", "Revision"), (1, "Template", "Template")] {
        if let Some(v) = docs.get(p).and_then(|d| texts(d, local).pop()) { fields.push(field(key, v, "Origin", false)); }
    }
    let note = if signed { "Signed document: read-only, because editing would break the signature." }
        else { "Names inside comments and tracked changes are not changed." };
    Ok((fields, vec![note.to_string()], !signed))
}

/// Copies the archive, replacing or adding the given parts. Everything else is copied byte for byte.
fn rewrite(path: &Path, changed: &[(&str, String)]) -> Result<(), String> {
    let mut z = open_zip(path)?;
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let add = |w: &mut ZipWriter<Cursor<Vec<u8>>>, name: &str, text: &str| -> Result<(), String> {
        w.start_file(name, opt).map_err(|_| BROKEN)?;
        w.write_all(text.as_bytes()).map_err(|_| BROKEN.into())
    };
    let mut done = Vec::new();
    for i in 0..z.len() {
        let f = z.by_index_raw(i).map_err(|_| BROKEN)?;
        match changed.iter().find(|c| c.0 == f.name()) {
            Some(c) => { add(&mut w, c.0, &c.1)?; done.push(c.0); }
            None => w.raw_copy_file(f).map_err(|_| BROKEN)?,
        }
    }
    for c in changed.iter().filter(|c| !done.contains(&c.0)) { add(&mut w, c.0, &c.1)?; }
    let out = w.finish().map_err(|_| BROKEN)?.into_inner();
    replace_file(path, &out)
}

fn replace_file(path: &Path, data: &[u8]) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".metra-tmp");
    let tmp = Path::new(&tmp);
    fs::write(tmp, data).and_then(|_| fs::rename(tmp, path)).map_err(|e| {
        let _ = fs::remove_file(tmp);
        format!("Could not save document: {e}")
    })
}

fn empty_part(name: &str) -> String {
    let body = match name {
        "docProps/core.xml" => format!("<cp:coreProperties xmlns:cp=\"{CP}\" xmlns:dc=\"{DC}\" xmlns:dcterms=\"{DCT}\" xmlns:xsi=\"{XSI}\"></cp:coreProperties>"),
        "docProps/app.xml" => format!("<Properties xmlns=\"{APP}\"></Properties>"),
        "docProps/custom.xml" => "<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/custom-properties\"></Properties>".into(),
        _ => format!("<office:document-meta xmlns:office=\"{OFFICE}\" office:version=\"1.2\"><office:meta></office:meta></office:document-meta>"),
    };
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{body}")
}

/// A new docProps part must also be declared, or Office ignores it.
fn register(z: &mut ZipArchive<File>, name: &str, changed: &mut Vec<(&str, String)>) -> Result<(), String> {
    let (ctype, rel) = if name.ends_with("core.xml") {
        ("application/vnd.openxmlformats-package.core-properties+xml", "http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties")
    } else {
        ("application/vnd.openxmlformats-officedocument.extended-properties+xml", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties")
    };
    for (file, root, child) in [
        ("[Content_Types].xml", "Types", format!("<Override PartName=\"/{name}\" ContentType=\"{ctype}\"/>")),
        ("_rels/.rels", "Relationships", format!("<Relationship Id=\"rIdMetra{}\" Type=\"{rel}\" Target=\"{name}\"/>", name.len())),
    ] {
        let mut x = match changed.iter().position(|c| c.0 == file) {
            Some(i) => changed.remove(i).1,
            None => part(z, file)?.ok_or(BROKEN)?,
        };
        if !x.contains(name) {
            let root_el = elements(&x, root).pop().ok_or(BROKEN)?;
            x.insert_str(root_el.inner.end, &child);
        }
        changed.push((file, x));
    }
    Ok(())
}

/// "2026:01:02 03:04:05" or ISO -> W3CDTF.
fn w3c_date(v: &str) -> Result<String, String> {
    let d = super::exif_write::norm_date(v)?;
    if !d.is_ascii() || d.len() != 19 { return Err("Date must look like 2026:12:31 23:59:59".into()); }
    Ok(format!("{}T{}Z", d[..10].replace(':', "-"), &d[11..]))
}

fn write_office(path: &Path, fmt: &str, edits: &[(String, String)]) -> Result<(), String> {
    let (names, specs) = parts(fmt);
    let mut z = open_zip(path)?;
    let mut changed: Vec<(&str, String)> = Vec::new();
    for (key, val) in edits {
        let &(_, p, local, prefix, ns) = specs.iter().find(|s| s.0 == key).ok_or_else(|| format!("{key} can't be edited"))?;
        let name = names[p];
        if !changed.iter().any(|c| c.0 == name) {
            let x = match part(&mut z, name)? {
                Some(x) => x,
                None => {
                    if is_ooxml(fmt) { register(&mut z, name, &mut changed)?; }
                    empty_part(name)
                }
            };
            changed.push((name, x));
        }
        let x = &mut changed.iter_mut().find(|c| c.0 == name).ok_or(BROKEN)?.1;
        let tag = if prefix.is_empty() { local.to_string() } else { format!("{prefix}:{local}") };
        let attr = if prefix.is_empty() { format!("xmlns=\"{ns}\"") } else { format!("xmlns:{prefix}=\"{ns}\"") };
        let one = |v: &str| format!("<{tag} {attr}>{}</{tag}>", escape(v));
        let val = val.trim();
        let new = if val.is_empty() {
            String::new()
        } else if key == "Tags" && !is_ooxml(fmt) {
            norm_tags(val).split(';').map(one).collect()
        } else if key == "Tags" {
            one(&norm_tags(val).replace(';', "; "))
        } else if key.starts_with("Date ") {
            let d = w3c_date(val)?;
            if is_ooxml(fmt) { format!("<{tag} {attr} xmlns:xsi=\"{XSI}\" xsi:type=\"dcterms:W3CDTF\">{d}</{tag}>") } else { one(d.trim_end_matches('Z')) }
        } else {
            one(val)
        };
        let parent = if !is_ooxml(fmt) { "meta" } else if p == 0 { "coreProperties" } else { "Properties" };
        put(x, local, parent, &new)?;
    }
    drop(z);
    rewrite(path, &changed)
}

fn strip_office(path: &Path, fmt: &str) -> Result<(), String> {
    let z = open_zip(path)?;
    let targets: &[&str] = if is_ooxml(fmt) { &["docProps/core.xml", "docProps/app.xml", "docProps/custom.xml"] } else { &["meta.xml"] };
    let changed: Vec<(&str, String)> = targets.iter()
        .filter(|t| z.file_names().any(|n| n == **t))
        .map(|t| (*t, empty_part(t)))
        .collect();
    drop(z);
    rewrite(path, &changed)
}

// ---------- PDF ----------

/// (field key, Info name)
const PDF_KEYS: [(&str, &str); 8] = [
    ("Title", "Title"), ("Subject", "Subject"), ("Authors", "Author"), ("Tags", "Keywords"),
    ("Program name", "Creator"), ("Producer", "Producer"), ("Date created", "CreationDate"), ("Date modified", "ModDate"),
];

fn find(b: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    b.get(from..)?.windows(needle.len()).position(|w| w == needle).map(|p| p + from)
}
fn is_ws(c: u8) -> bool { matches!(c, 0 | 9 | 10 | 12 | 13 | 32) }
fn is_delim(c: u8) -> bool { is_ws(c) || b"()<>[]{}/%".contains(&c) }

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() {
        if b[i] == b'%' { while i < b.len() && b[i] != b'\n' && b[i] != b'\r' { i += 1; } }
        else if is_ws(b[i]) { i += 1; }
        else { break; }
    }
    i
}

fn uint(b: &[u8], i: usize) -> Option<(u64, usize)> {
    let e = i + b.get(i..)?.iter().take_while(|c| c.is_ascii_digit()).count();
    Some((std::str::from_utf8(&b[i..e]).ok()?.parse().ok()?, e))
}

/// `N G R` at `i`.
fn reference(b: &[u8], i: usize) -> Option<((u64, u64), usize)> {
    let (n, i) = uint(b, i)?;
    let (g, i) = uint(b, skip_ws(b, i))?;
    let i = skip_ws(b, i);
    (b.get(i) == Some(&b'R')).then_some(((n, g), i + 1))
}

/// End of the object starting at `i`.
fn skip_value(b: &[u8], i: usize, depth: u8) -> Option<usize> {
    if depth > 32 { return None; }
    match *b.get(i)? {
        b'(' => {
            let (mut j, mut level) = (i, 0u32);
            while j < b.len() {
                match b[j] {
                    b'\\' => j += 1,
                    b'(' => level += 1,
                    b')' => { level -= 1; if level == 0 { return Some(j + 1); } }
                    _ => {}
                }
                j += 1;
            }
            None
        }
        b'<' if b.get(i + 1) == Some(&b'<') => dict(b, i, depth + 1).map(|d| d.1),
        b'<' => find(b, b">", i).map(|e| e + 1),
        b'[' => {
            let mut j = skip_ws(b, i + 1);
            while *b.get(j)? != b']' { j = skip_ws(b, skip_value(b, j, depth + 1)?); }
            Some(j + 1)
        }
        c => {
            if c.is_ascii_digit() { if let Some((_, e)) = reference(b, i) { return Some(e); } }
            let s = if c == b'/' { i + 1 } else { i };
            let e = s + b[s..].iter().take_while(|c| !is_delim(**c)).count();
            (e > i).then_some(e)
        }
    }
}

type Entries = Vec<(Vec<u8>, Range<usize>)>;

fn dict(b: &[u8], i: usize, depth: u8) -> Option<(Entries, usize)> {
    if b.get(i..i + 2)? != b"<<" { return None; }
    let mut j = skip_ws(b, i + 2);
    let mut out = Vec::new();
    loop {
        if b.get(j..j + 2)? == b">>" { return Some((out, j + 2)); }
        if *b.get(j)? != b'/' { return None; }
        let ke = skip_value(b, j, depth)?;
        let vs = skip_ws(b, ke);
        let ve = skip_value(b, vs, depth)?;
        out.push((b[j + 1..ke].to_vec(), vs..ve));
        j = skip_ws(b, ve);
    }
}

fn get<'a>(e: &'a Entries, key: &str) -> Option<&'a Range<usize>> { e.iter().rev().find(|x| x.0 == key.as_bytes()).map(|x| &x.1) }

/// Start of the content of every `n g obj` definition.
fn objects(b: &[u8], (n, g): (u64, u64)) -> Vec<usize> {
    let pat = format!("{n} {g} obj");
    let (mut out, mut from) = (Vec::new(), 0);
    while let Some(p) = find(b, pat.as_bytes(), from) {
        from = p + pat.len();
        if p == 0 || !b[p - 1].is_ascii_digit() { out.push(skip_ws(b, from)); }
    }
    out
}

struct Pdf {
    startxref: usize,
    xref_stream: bool,
    size: u64,
    root: Vec<u8>,
    id: Option<Vec<u8>>,
    /// Info references, newest trailer first.
    infos: Vec<(u64, u64)>,
    /// Info in the newest trailer.
    info: Option<(u64, u64)>,
    encrypted: bool,
}

fn parse_pdf(b: &[u8]) -> Option<Pdf> {
    let sx = b.windows(9).rposition(|w| w == b"startxref")?;
    let startxref = uint(b, skip_ws(b, sx + 9))?.0 as usize;
    let mut p = Pdf { startxref, xref_stream: false, size: 0, root: vec![], id: None, infos: vec![], info: None, encrypted: false };
    let (mut at, mut seen) = (Some(startxref), Vec::new());
    while let Some(off) = at.filter(|o| !seen.contains(o) && seen.len() < 64) {
        let first = seen.is_empty();
        seen.push(off);
        let classic = b.get(off..)?.starts_with(b"xref");
        let start = if classic { skip_ws(b, find(b, b"trailer", off)? + 7) } else { find(b, b"<<", off)? };
        let (d, _) = dict(b, start, 0)?;
        let raw = |k: &str| get(&d, k).map(|r| b[r.clone()].to_vec());
        let info = get(&d, "Info").and_then(|r| reference(b, r.start)).map(|x| x.0);
        if first {
            p.xref_stream = !classic;
            p.size = uint(b, get(&d, "Size")?.start)?.0;
            p.root = raw("Root")?;
            p.id = raw("ID");
            p.info = info;
        }
        if let Some(i) = info { if !p.infos.contains(&i) { p.infos.push(i); } }
        p.encrypted |= get(&d, "Encrypt").is_some();
        at = get(&d, "Prev").and_then(|r| uint(b, r.start)).map(|x| x.0 as usize);
    }
    Some(p)
}

fn compressed_xmp(b: &[u8]) -> bool {
    let mut from = 0;
    while let Some(p) = find(b, b"/Metadata", from) {
        from = p + 9;
        let Some(s) = b[..p].windows(2).rposition(|w| w == b"<<") else { continue };
        if let Some((d, _)) = dict(b, s, 0) {
            if get(&d, "Type").map_or(false, |r| &b[r.clone()] == b"/Metadata") && get(&d, "Filter").is_some() { return true; }
        }
    }
    false
}

fn blank_xmp(b: &mut [u8]) {
    for (open, close) in [(&b"<x:xmpmeta"[..], &b"</x:xmpmeta>"[..]), (&b"<rdf:RDF"[..], &b"</rdf:RDF>"[..])] {
        let mut from = 0;
        while let Some(s) = find(b, open, from) {
            let Some(e) = find(b, close, s) else { break };
            from = e + close.len();
            b[s..from].fill(b' ');
        }
    }
}

fn text_string(b: &[u8], r: &Range<usize>) -> Option<String> {
    let s = &b[r.clone()];
    let bytes = match s.first()? {
        b'(' => {
            let (mut out, mut i, end) = (Vec::new(), 1, s.len() - 1);
            while i < end {
                if s[i] != b'\\' { out.push(s[i]); i += 1; continue; }
                i += 1;
                if i >= end { break; }
                match s[i] {
                    b'n' => out.push(b'\n'), b'r' => out.push(b'\r'), b't' => out.push(b'\t'),
                    b'0'..=b'7' => {
                        let (mut v, mut k) = (0u32, 0);
                        while k < 3 && i < end && (b'0'..=b'7').contains(&s[i]) { v = v * 8 + (s[i] - b'0') as u32; i += 1; k += 1; }
                        out.push(v as u8);
                        continue;
                    }
                    b'\r' | b'\n' => {}
                    c => out.push(c),
                }
                i += 1;
            }
            out
        }
        b'<' if s.get(1) != Some(&b'<') => {
            let hex: Vec<u8> = s[1..s.len() - 1].iter().copied().filter(|c| c.is_ascii_hexdigit()).collect();
            hex.chunks(2).map(|c| {
                let d = |x: u8| (x as char).to_digit(16).unwrap_or(0) as u8;
                d(c[0]) * 16 + c.get(1).map_or(0, |x| d(*x))
            }).collect()
        }
        _ => return None,
    };
    Some(if let Some(u) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        String::from_utf16_lossy(&u.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>())
    } else if let Some(u) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(u).into_owned()
    } else {
        bytes.iter().map(|&c| c as char).collect()
    })
}

fn pdf_literal(v: &str) -> Vec<u8> {
    if v.bytes().all(|c| (0x20..0x7F).contains(&c)) {
        format!("({})", v.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)")).into_bytes()
    } else {
        let hex: String = v.encode_utf16().map(|u| format!("{u:04X}")).collect();
        format!("<FEFF{hex}>").into_bytes()
    }
}

/// Content range of a string value, following one indirect reference.
fn resolve(b: &[u8], r: &Range<usize>) -> Range<usize> {
    if let Some((id, _)) = reference(b, r.start) {
        if let Some(&s) = objects(b, id).last() {
            if let Some(e) = skip_value(b, s, 0) { return s..e; }
        }
    }
    r.clone()
}

/// Empties a string object in place, keeping every byte offset.
fn blank_string(b: &mut [u8], r: Range<usize>) {
    if r.len() >= 2 && matches!(b[r.start], b'(' | b'<') && b.get(r.start + 1) != Some(&b'<') {
        let close = if b[r.start] == b'(' { b')' } else { b'>' };
        b[r.clone()].fill(b' ');
        b[r.start] = if close == b')' { b'(' } else { b'<' };
        b[r.start + 1] = close;
    }
}

fn info_dicts(b: &[u8], id: (u64, u64)) -> Vec<(Range<usize>, Entries)> {
    objects(b, id).into_iter().filter_map(|s| dict(b, s, 0).map(|(e, end)| (s..end, e))).collect()
}

fn load_pdf(path: &Path) -> Result<(Vec<u8>, Pdf), String> {
    if fs::metadata(path).map_or(0, |m| m.len()) > MAX_PDF { return Err("PDF is larger than 128 MB".into()); }
    let b = fs::read(path).map_err(|e| format!("Could not open file: {e}"))?;
    let p = parse_pdf(&b).ok_or(BROKEN)?;
    Ok((b, p))
}

fn pdf_blocker(b: &[u8], p: &Pdf) -> Option<&'static str> {
    if p.encrypted { Some("This document is encrypted") }
    else if find(b, b"/ByteRange", 0).is_some() { Some("This document is signed") }
    else if p.infos.iter().any(|i| info_dicts(b, *i).is_empty()) || compressed_xmp(b) { Some("This PDF keeps its metadata compressed") }
    else { None }
}

fn read_pdf(path: &Path) -> Result<(Vec<MetadataField>, Vec<String>, bool), String> {
    let (b, p) = load_pdf(path)?;
    let blocker = pdf_blocker(&b, &p);
    let info = p.info.filter(|_| !p.encrypted).and_then(|i| info_dicts(&b, i).pop());
    let fields = PDF_KEYS.iter().map(|&(key, name)| {
        let v = info.as_ref().and_then(|(_, e)| get(e, name)).and_then(|r| text_string(&b, &resolve(&b, r))).unwrap_or_default();
        let v = match key {
            "Tags" => norm_tags(&v.replace(',', ";")),
            "Date created" | "Date modified" => {
                let d: String = v.trim_start_matches("D:").chars().take_while(char::is_ascii_digit).collect();
                if d.len() >= 8 {
                    let d = format!("{d:0<14}");
                    format!("{}:{}:{} {}:{}:{}", &d[..4], &d[4..6], &d[6..8], &d[8..10], &d[10..12], &d[12..14])
                } else { v }
            }
            _ => v,
        };
        let cat = if matches!(key, "Title" | "Subject" | "Tags") { "Description" } else { "Origin" };
        field(key, v, cat, blocker.is_none())
    }).collect();
    let note = blocker.map_or_else(
        || "Pictures inside the PDF and earlier page revisions are not changed.".to_string(),
        |m| format!("Read-only: {m}."),
    );
    Ok((fields, vec![note], blocker.is_none()))
}

fn strip_pdf(path: &Path) -> Result<(), String> {
    let (mut b, p) = load_pdf(path)?;
    if let Some(m) = pdf_blocker(&b, &p) { return Err(m.into()); }
    for &id in &p.infos {
        for (span, entries) in info_dicts(&b, id) {
            for (_, r) in &entries {
                let target = resolve(&b, r);
                blank_string(&mut b, target);
            }
            b[span.clone()].fill(b' ');
            b[span.start..span.start + 4].copy_from_slice(b"<<>>");
        }
    }
    blank_xmp(&mut b);
    replace_file(path, &b)
}

fn write_pdf(path: &Path, edits: &[(String, String)]) -> Result<(), String> {
    let (mut b, p) = load_pdf(path)?;
    if let Some(m) = pdf_blocker(&b, &p) { return Err(m.into()); }
    let current = p.info.and_then(|i| info_dicts(&b, i).pop());
    let mut out: Vec<(Vec<u8>, Vec<u8>)> = current.as_ref()
        .map(|(_, e)| e.iter().map(|(k, r)| (k.clone(), b[r.clone()].to_vec())).collect())
        .unwrap_or_default();
    let mut drop_strings = Vec::new();
    for (key, val) in edits {
        let name = PDF_KEYS.iter().find(|k| k.0 == key).ok_or_else(|| format!("{key} can't be edited"))?.1;
        if let Some(r) = current.as_ref().and_then(|(_, e)| get(e, name)) { drop_strings.push(resolve(&b, r)); }
        out.retain(|x| x.0 != name.as_bytes());
        let mut v = val.trim().to_string();
        if v.is_empty() { continue; }
        if key.starts_with("Date ") {
            v = format!("D:{}", super::exif_write::norm_date(&v)?.replace([':', ' '], ""));
        } else if key == "Tags" {
            v = norm_tags(&v).replace(';', ", ");
        }
        out.push((name.as_bytes().to_vec(), pdf_literal(&v)));
    }
    let mut new = b"<<".to_vec();
    for (k, v) in &out { new.push(b'/'); new.extend(k); new.push(b' '); new.extend(v); }
    new.extend(b">>");

    for r in drop_strings { blank_string(&mut b, r); }
    blank_xmp(&mut b);
    let mut spans: Vec<Range<usize>> = p.infos.iter().flat_map(|&i| info_dicts(&b, i)).map(|d| d.0).collect();
    // the live definition is reused when the new dictionary fits, so nothing needs to be appended
    let live = current.as_ref().map(|c| c.0.clone());
    for s in &spans {
        b[s.clone()].fill(b' ');
        b[s.start..s.start + 4].copy_from_slice(b"<<>>");
    }
    spans.clear();
    if let Some(s) = live.filter(|s| new.len() <= s.len()) {
        b[s.clone()].fill(b' ');
        b[s.start..s.start + new.len()].copy_from_slice(&new);
    } else if !out.is_empty() {
        let (n, g) = current.as_ref().and(p.info).unwrap_or((p.size, 0));
        b.push(b'\n');
        let at = b.len();
        b.extend(format!("{n} {g} obj\n").as_bytes());
        b.extend(&new);
        b.extend(b"\nendobj\n");
        let xref = b.len();
        let mut trailer = format!(" /Info {n} {g} R /Prev {} /Root ", p.startxref).into_bytes();
        trailer.extend(&p.root);
        if let Some(id) = &p.id { trailer.extend(b" /ID "); trailer.extend(id); }
        if p.xref_stream {
            let x = p.size.max(n + 1);
            let mut data = Vec::new();
            for (off, gen) in [(at, g), (xref, 0)] {
                data.push(1);
                data.extend((off as u32).to_be_bytes());
                data.extend((gen as u16).to_be_bytes());
            }
            b.extend(format!("{x} 0 obj\n<< /Type /XRef /Size {} /Index [{n} 1 {x} 1] /W [1 4 2] /Length {}", x + 1, data.len()).as_bytes());
            b.extend(&trailer);
            b.extend(b" >>\nstream\n");
            b.extend(data);
            b.extend(b"\nendstream\nendobj\n");
        } else {
            b.extend(format!("xref\n0 1\n0000000000 65535 f \n{n} 1\n{at:010} {g:05} n \ntrailer\n<< /Size {}", p.size.max(n + 1)).as_bytes());
            b.extend(&trailer);
            b.extend(b" >>\n");
        }
        b.extend(format!("startxref\n{xref}\n%%EOF\n").as_bytes());
    }
    replace_file(path, &b)
}

// ---------- entry points ----------

/// `(fields, notes, writable)`.
pub fn read(path: &Path, fmt: &str) -> Result<(Vec<MetadataField>, Vec<String>, bool), String> {
    if fmt == "PDF Document" { read_pdf(path) } else { read_office(path, fmt) }
}

/// Applies `(field, value)` edits; an empty value removes the field.
pub fn write(path: &Path, fmt: &str, edits: &[(String, String)], make_backup: bool) -> Result<(), String> {
    if !read(path, fmt)?.2 { return Err("This document is read-only (encrypted, signed or compressed)".into()); }
    if make_backup { create_backup(path)?; }
    if fmt == "PDF Document" { write_pdf(path, edits) } else { write_office(path, fmt, edits) }
}

pub fn strip(path: &Path, fmt: &str, make_backup: bool) -> Result<(), String> {
    if !read(path, fmt)?.2 { return Err("This document is read-only (encrypted, signed or compressed)".into()); }
    if make_backup { create_backup(path)?; }
    if fmt == "PDF Document" { strip_pdf(path) } else { strip_office(path, fmt) }
}
