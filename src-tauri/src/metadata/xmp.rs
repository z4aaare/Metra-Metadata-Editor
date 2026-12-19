//! Small XMP helper (no XML crate, keeps the APK light). It reads and writes only the properties Metra manages,
//! and edits the packet as text so everything else in an existing packet is left untouched.

#[derive(Clone, Copy, PartialEq)]
enum Form { Simple, Alt, Seq, Bag }

/// (Metra field key, XMP property, form)
const MAP: &[(&str, &str, Form)] = &[
    ("Title", "dc:title", Form::Alt),
    ("Comments", "dc:description", Form::Alt),
    ("Authors", "dc:creator", Form::Seq),
    ("Copyright", "dc:rights", Form::Alt),
    ("Tags", "dc:subject", Form::Bag),
    ("Rating", "xmp:Rating", Form::Simple),
    ("RatingPercent", "MicrosoftPhoto:Rating", Form::Simple),
    ("Program name", "xmp:CreatorTool", Form::Simple),
    ("Date taken", "photoshop:DateCreated", Form::Simple),
];

const NS: &[(&str, &str)] = &[
    ("dc", "http://purl.org/dc/elements/1.1/"),
    ("xmp", "http://ns.adobe.com/xap/1.0/"),
    ("MicrosoftPhoto", "http://ns.microsoft.com/photo/1.0/"),
    ("photoshop", "http://ns.adobe.com/photoshop/1.0/"),
];

pub fn supports(key: &str) -> bool { MAP.iter().any(|m| m.0 == key) }

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
fn unesc(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn is_ws(c: char) -> bool { c.is_ascii_whitespace() }

/// Byte range of `<name ...>...</name>` or `<name .../>` (first occurrence), plus the inner text if any.
fn find_elem(s: &str, name: &str) -> Option<(usize, usize, Option<(usize, usize)>)> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(i) = s[from..].find(&open) {
        let st = from + i;
        let after = st + open.len();
        match s[after..].chars().next() {
            Some(c) if is_ws(c) || c == '>' || c == '/' => {
                let gt = after + s[after..].find('>')?;
                if s[..gt].ends_with('/') { return Some((st, gt + 1, None)); }
                let close = format!("</{name}>");
                let ce = gt + 1 + s[gt + 1..].find(&close)?;
                return Some((st, ce + close.len(), Some((gt + 1, ce))));
            }
            _ => from = after,
        }
    }
    None
}

/// Byte range (including the leading whitespace) and value of ` name="value"`.
fn find_attr(s: &str, name: &str) -> Option<(usize, usize, String)> {
    for q in ['"', '\''] {
        let pat = format!("{name}={q}");
        let mut from = 0;
        while let Some(i) = s[from..].find(&pat) {
            let at = from + i;
            from = at + pat.len();
            if !s[..at].chars().next_back().map_or(false, is_ws) { continue; }
            let vs = at + pat.len();
            let ve = vs + s[vs..].find(q)?;
            let mut st = at;
            while st > 0 && s[..st].chars().next_back().map_or(false, is_ws) { st -= 1; }
            return Some((st, ve + 1, unesc(&s[vs..ve])));
        }
    }
    None
}

fn remove_named(s: &mut String, name: &str) -> bool {
    let mut changed = false;
    while let Some((a, b, _)) = find_attr(s, name) { s.replace_range(a..b, ""); changed = true; }
    while let Some((a, b, _)) = find_elem(s, name) { s.replace_range(a..b, ""); changed = true; }
    changed
}

fn remove_prefixed(s: &mut String, prefix: &str) {
    let mut guard = 0;
    while guard < 200 {
        guard += 1;
        let mut found = None;
        for (i, _) in s.match_indices(prefix) {
            if s[..i].chars().next_back().map_or(false, |c| c == '<' || is_ws(c)) {
                let end = s[i..].find(|c: char| !(c.is_ascii_alphanumeric() || c == ':' || c == '_' || c == '-')).map_or(s.len(), |e| i + e);
                found = Some(s[i..end].to_string());
                break;
            }
        }
        match found { Some(n) => { if !remove_named(s, &n) { break; } } None => break }
    }
}

fn li_items(inner: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = inner;
    while let Some(i) = rest.find("<rdf:li") {
        let Some(gt) = rest[i..].find('>') else { break };
        let st = i + gt + 1;
        if rest[..st].ends_with("/>") { rest = &rest[st..]; continue; }
        let Some(e) = rest[st..].find("</rdf:li>") else { break };
        let t = unesc(rest[st..st + e].trim());
        if !t.is_empty() { out.push(t); }
        rest = &rest[st + e + 9..];
    }
    out
}

/// Managed properties found in an XMP packet, as `(field key, value)`.
pub fn read(xmp: &str) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for &(key, prop, form) in MAP {
        let v = if let Some((_, _, v)) = find_attr(xmp, prop) {
            v
        } else if let Some((_, _, Some((a, b)))) = find_elem(xmp, prop) {
            let inner = &xmp[a..b];
            match form {
                Form::Simple => unesc(inner.trim()),
                Form::Alt => li_items(inner).into_iter().next().unwrap_or_default(),
                Form::Seq | Form::Bag => li_items(inner).join(";"),
            }
        } else { continue };
        if !v.is_empty() { out.push((key, v)); }
    }
    out
}

fn elem(prop: &str, form: Form, val: &str) -> String {
    match form {
        Form::Simple => format!("<{prop}>{}</{prop}>", esc(val)),
        Form::Alt => format!("<{prop}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{prop}>", esc(val)),
        Form::Seq | Form::Bag => {
            let tag = if form == Form::Seq { "rdf:Seq" } else { "rdf:Bag" };
            let items: String = val.split(';').map(str::trim).filter(|t| !t.is_empty()).map(|t| format!("<rdf:li>{}</rdf:li>", esc(t))).collect();
            format!("<{prop}><{tag}>{items}</{tag}></{prop}>")
        }
    }
}

const FRESH: &str = "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n<rdf:Description rdf:about=\"\"></rdf:Description>\n</rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>";

/// Applies edits to a packet. Returns `None` when there is nothing to store and no packet existed.
/// `strip_gps` removes every `exif:GPS*` property.
pub fn apply(old: Option<&str>, edits: &[(String, String)], strip_gps: bool) -> Option<String> {
    let managed: Vec<&(String, String)> = edits.iter().filter(|(k, _)| supports(k)).collect();
    if managed.is_empty() && !strip_gps { return old.map(str::to_string); }
    let any_value = managed.iter().any(|(_, v)| !v.trim().is_empty());
    if old.is_none() && !any_value { return None; }
    let mut s = old.unwrap_or(FRESH).to_string();
    if !s.contains("<rdf:Description") { s = FRESH.to_string(); }
    if strip_gps { remove_prefixed(&mut s, "exif:GPS"); }
    let mut add = String::new();
    let mut used: Vec<&str> = Vec::new();
    for (k, v) in &managed {
        let &(_, prop, form) = MAP.iter().find(|m| m.0 == k).unwrap();
        remove_named(&mut s, prop);
        let val = v.trim();
        if !val.is_empty() {
            add.push_str(&elem(prop, form, val));
            used.push(prop.split(':').next().unwrap());
        }
    }
    // Open the first Description for insertion (turn a self-closing one into an open one).
    let d = s.find("<rdf:Description")?;
    let gt = d + s[d..].find('>')?;
    if s[..gt].ends_with('/') {
        s.replace_range(gt - 1..=gt, "></rdf:Description>");
    }
    let gt = d + s[d..].find('>')?;
    let decl: String = NS.iter()
        .filter(|(p, _)| used.contains(p) && !s[d..gt].contains(&format!("xmlns:{p}=")))
        .map(|(p, u)| format!(" xmlns:{p}=\"{u}\""))
        .collect();
    let close = gt + s[gt..].find("</rdf:Description>")?;
    s.insert_str(close, &add);
    s.insert_str(d + "<rdf:Description".len(), &decl);
    Some(s)
}

/// A standalone `.xmp` sidecar for the given fields.
pub fn sidecar(fields: &[(String, String)]) -> String {
    apply(None, fields, false).unwrap_or_else(|| FRESH.to_string())
}

const JPEG_XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";

/// Removes `exif:GPS*` properties from the XMP APP1 segment(s) of a JPEG held in memory.
pub fn sanitize_jpeg_xmp_gps(data: &mut Vec<u8>) {
    let mut pos = 2usize;
    while pos + 4 <= data.len() && data[pos] == 0xFF {
        let m = data[pos + 1];
        if m == 0xDA || m == 0xD9 { break; }
        let end = pos + 2 + u16::from_be_bytes([data[pos + 2], data[pos + 3]]) as usize;
        if end < pos + 4 || end > data.len() { break; }
        if m == 0xE1 && data[pos + 4..end].starts_with(JPEG_XMP) {
            let text = String::from_utf8_lossy(&data[pos + 4 + JPEG_XMP.len()..end]).into_owned();
            let mut t = text.clone();
            remove_prefixed(&mut t, "exif:GPS");
            let len = 2 + JPEG_XMP.len() + t.len();
            if t != text && len <= 0xFFFF {
                let mut seg = vec![0xFF, 0xE1];
                seg.extend((len as u16).to_be_bytes());
                seg.extend(JPEG_XMP);
                seg.extend(t.as_bytes());
                data.splice(pos..end, seg.iter().copied());
                pos += seg.len();
                continue;
            }
        }
        pos = end;
    }
}
