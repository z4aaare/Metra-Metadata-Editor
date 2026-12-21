# Roadmap: supporting more formats

## Status after 0.4.0
Done: format registry (field `kind` + canonical ids, unified `cmd_save_metadata`), PNG `eXIf`/XMP/`tEXt`, WebP `EXIF`/`XMP `, TIFF/DNG/RAW copy-on-write plus XMP sidecar, one-tap remove location, resume after kill, batch edit, Open with / Share to Metra, Indonesian, `cargo test` in CI.
0.5.0 shipped: audio through `lofty` (MP3, M4A, FLAC, OGG, Opus, WAV, AIFF, AAC), MP4/MOV tags, dates and GPS, read-only WMA/WMV/ASF/AVI, the Raw Tag Editor and categorized, pinnable presets. Next (0.6.0): Documents (DOCX / PDF / ODT), Recent Edit, Diff popup and Safe to Share.

### HEIC / AVIF / JPEG XL evaluation (0.4.0)
- **Read** works: Metra parses the ISO-BMFF `meta` box (`iinf` + `iloc`) for the `Exif` and XMP items, and the JPEG XL `Exif` / `xml ` boxes.
- **Write is deferred.** In HEIC/AVIF the Exif is an item whose offset and length live in `iloc`. Changing its size moves `mdat`, so every item offset must be rewritten (plus `iref`, thumbnails, grids, Live Photo and burst data). A bug here makes the photo unreadable. `little_exif` lists these formats, but it also adds size to an APK with a 12 MB target, and it has not been tried on real iPhone files. If it is adopted, write to a temp file, re-read it, and compare the image items before replacing anything.
- JPEG XL is easier (independent boxes) and is the first candidate once there is real test data. Files with Brotli-compressed (`brob`) metadata stay read-only.


Metra edits JPEG (EXIF), MP3 (ID3v2 + cover) and PNG (text). This is the plan to go wider, ordered by value per effort.
Crate facts below were checked against the crates' own README/source.

## Where the code stands
`inspect_file` picks a reader with an if/else on the detected type, and `app.js` has `fmt === "JPEG Image"` style branches for saving. Adding a format today means touching both. Fix that first (step 0), then each new format is one new Rust file.

## Step 0: a format registry (do this before adding formats)
- Rust: a small trait `Handler { sniff(&[u8]) -> bool; read(path) -> Inspection; write(path, edits, extras) }` and a list of handlers.
- Backend returns per file: `kind`, `fields` (already generic), `options` per field (already via `cmd_field_options`), and **capabilities** (`writable`, `cover`, `gps`, `strip`).
- UI: one generic `cmd_save_metadata(path, edits, extras)`. No more `if fmt === ...` in `applyEdits`; the cover card and map show when the capability is present.
- Add `cargo test` to CI (needs `libwebkit2gtk-4.1-dev` on the runner) so each format ships with tests.
- Keep a `testdata/` folder of tiny real files per format (a few KB each).

## Priority list

| # | Format | What users edit | How | Effort | Notes |
|---|--------|-----------------|-----|--------|-------|
| 1 | **M4A / MP4 audio, FLAC, OGG, Opus, WAV, AIFF** | title, artist, album, year, track, genre, lyrics, **cover** | `lofty` crate (one API for all). Its README lists MP4 `ilst`, Vorbis Comments, ID3v2, RIFF INFO | M | Biggest visible win. Could also replace the `id3` crate so MP3 uses the same code path. Re-run the MP3 tests on it first |
| 2 | **WebP, PNG eXIf** | EXIF (author, copyright, GPS) | extend the existing EXIF writer: WebP = RIFF `EXIF` chunk, PNG = `eXIf` chunk. Or `little_exif` (lists JPEG, PNG, TIFF, WebP, HEIF/HEIC/AVIF, JXL) | S-M | Reuses `exif_write.rs` almost as-is |
| 3 | **DNG / TIFF (and TIFF-based RAW: NEF, ARW, CR2, ORF, RW2)** | author, copyright, description, software, dates, GPS | **copy-on-write IFD**: append a new IFD0 and new tag data at the *end* of the file, then change the 4-byte IFD0 pointer in the header. Image data is never moved, so strip offsets and MakerNotes stay valid | M | Do not rewrite the file like a JPEG. DNG is TIFF-based, but `little_exif` does not list DNG, so test it on real files before relying on it |
| 3b | **RAW via XMP sidecar** | same fields | write `IMG_0001.xmp` next to the file (what Lightroom/darktable do). Zero risk to the RAW | S | Needs SAF folder access on Android, otherwise offer "Save .xmp" |
| 4 | **MP4 / MOV / 3GP video** | creation date, title, GPS (`©xyz`) | iTunes atoms with `lofty` (MP4) or `mp4ameta`; creation date lives in `mvhd` | M | "Change video date" is a very common need |
| 5 | **PDF** | title, author, subject, keywords, creator, dates | `lopdf` (Info dictionary), or an incremental update appended to the file (no crate) | S-M | Also offer "remove metadata" |
| 6 | **DOCX / XLSX / PPTX** | author, last modified by, title, dates | ZIP + edit `docProps/core.xml` (`zip` crate) | S | Great for privacy scrubbing |
| 7 | **HEIC / AVIF (iPhone photos)** | EXIF, GPS | read first; write is hard (ISO-BMFF item tables). `little_exif` lists HEIF/HEIC/AVIF write support, evaluate it | L | Test on real iPhone files |
| 8 | **GIF, BMP** | little metadata | skip | n/a | |

Android note: DNG/RAW/HEIC work only if the file picker returns the real file. Pick from Files → Internal storage, not Photos.

## Product ideas (beyond formats)
Items 1, 2, 3, 4 and 7 shipped in 0.4.0.
1. **Open with Metra / Share to Metra:** add intent filters (`VIEW`, `SEND` for `image/*`, `audio/*`) so you can edit straight from the gallery or file manager. Biggest day-to-day UX win. Needs a CI step that patches `AndroidManifest.xml` and a Tauri plugin or a Kotlin shim to read the incoming URI.
2. **Batch edit:** pick many files, set author/copyright/album once. Same engine, loop over the work copies.
3. **One-tap "Remove location before sharing".**
4. **Indonesian language** (strings are already in one place per screen; move them to a small dictionary).
5. **Accessibility pass** with TalkBack (labels exist on icon buttons, check focus order in sheets).
6. **Obtainium / F-Droid style updates:** GitHub Releases with stable asset names already work with Obtainium.
7. **Crash-safe working copy:** keep the last work file and offer "Resume" after the app is killed.

## Risks to keep in mind
- Every new writer needs round-trip tests that prove untouched bytes/tags survive. The MP3 and EXIF tests are the template.
- APK size: each crate adds code. Measure the CI APK before and after (target: stay under ~10 MB).
- Android scoped storage: overwriting the original is often blocked, "Save a copy" stays the default.
