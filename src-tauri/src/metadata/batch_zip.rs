//! 0.6.0 Batch `.zip` output. Pure std + `zip` (Stored only), no Tauri types, so it is unit-tested on its own.
//! The archive is streamed file by file straight to disk: nothing but a copy buffer lives in RAM.
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

const MAX_NAME: usize = 120;

/// A safe flat entry name: no directories, no `..`, no reserved or control characters, never empty, keeps the extension.
pub fn sanitize_entry(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let clean: String = last
        .chars()
        .map(|c| if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') { '_' } else { c })
        .collect();
    let clean = clean.trim().trim_start_matches('.').trim_end_matches(['.', ' ']).to_string();
    if clean.is_empty() { return "file".into(); }
    if clean.chars().count() <= MAX_NAME { return clean; }
    match clean.rfind('.').filter(|&i| i > 0 && clean[i..].chars().count() <= 10) {
        Some(i) => {
            let ext = &clean[i..];
            let stem: String = clean[..i].chars().take(MAX_NAME - ext.chars().count()).collect();
            format!("{stem}{ext}")
        }
        None => clean.chars().take(MAX_NAME).collect(),
    }
}

fn with_suffix(name: &str, n: usize) -> String {
    match name.rfind('.').filter(|&i| i > 0) {
        Some(i) => format!("{}_{n}{}", &name[..i], &name[i..]),
        None => format!("{name}_{n}"),
    }
}

/// Sanitises every name and makes them unique (case-insensitive): the second `a.jpg` becomes `a_2.jpg`, then `a_3.jpg`.
pub fn unique_names(raw: &[&str]) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    raw.iter()
        .map(|r| {
            let base = sanitize_entry(r);
            let mut cand = base.clone();
            let mut n = 2;
            while !seen.insert(cand.to_lowercase()) {
                cand = with_suffix(&base, n);
                n += 1;
            }
            cand
        })
        .collect()
}

/// Name of the archive file itself: sanitised and always ending in `.zip`.
pub fn zip_file_name(raw: &str) -> String {
    let n = sanitize_entry(raw);
    if n == "file" { return "Metra-batch.zip".into(); }
    if n.to_ascii_lowercase().ends_with(".zip") { n } else { format!("{n}.zip") }
}

/// Streams `(source file, entry name)` pairs into a flat Stored archive at `out`. A failed run leaves no partial file.
/// Entry names must already be unique and safe (`unique_names`).
pub fn write_zip(items: &[(PathBuf, String)], out: &Path) -> Result<(), String> {
    let run = || -> Result<(), String> {
        let file = File::create(out).map_err(|e| format!("Could not create the .zip: {e}"))?;
        let mut zw = ZipWriter::new(BufWriter::new(file));
        for (src, name) in items {
            let mut f = File::open(src).map_err(|e| format!("Could not read {name}: {e}"))?;
            let big = f.metadata().map(|m| m.len() >= u32::MAX as u64).unwrap_or(false);
            let opt = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(big);
            zw.start_file(name.as_str(), opt).map_err(|e| format!("Could not add {name}: {e}"))?;
            io::copy(&mut f, &mut zw).map_err(|e| format!("Could not add {name}: {e}"))?;
        }
        let mut w = zw.finish().map_err(|e| format!("Could not finish the .zip: {e}"))?;
        w.flush().map_err(|e| e.to_string())
    };
    let r = run();
    if r.is_err() { let _ = fs::remove_file(out); }
    r
}
