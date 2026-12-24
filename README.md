<div align="center">

<img src="branding/logo.svg" width="96" alt="Metra AC-3 logo" />

# Metra

**See and clean up what your files say about you, on your phone.**

[![Version 1.0.0](https://img.shields.io/badge/Version-1.0.0-2563EB?style=flat-square&labelColor=0F172A)](https://github.com/z4aaare/Metra-Metadata-Editor/releases/latest)
[![Android 7.0+ (API 24+, arm64)](https://img.shields.io/badge/Android-7.0%2B%20(API%2024%2B%2C%20arm64)-16A34A?style=flat-square&labelColor=0F172A)](https://github.com/z4aaare/Metra-Metadata-Editor)
[![License MIT](https://img.shields.io/badge/License-MIT-64748B?style=flat-square&labelColor=0F172A)](LICENSE)
[![Offline-first: No ads | No tracking](https://img.shields.io/badge/Offline--first-No%20ads%20%7C%20No%20tracking-0F766E?style=flat-square&labelColor=0F172A)](#privacy-and-security)
[![Download Latest APK](https://img.shields.io/badge/Download-Latest%20APK-2563EB?style=flat-square&labelColor=0F172A)](https://github.com/z4aaare/Metra-Metadata-Editor/releases/latest)

<sub>Open source (MIT) · no ads, no analytics, no account</sub>

[**Download APK**](https://github.com/z4aaare/Metra-Metadata-Editor/releases/latest) · [**Changelog**](CHANGELOG.md) · [**Roadmap**](docs/ROADMAP.md) · [**Security**](SECURITY.md)

</div>

<table>
<tr>
<td><strong>Privacy Check</strong><br>See at a glance whether a file carries GPS, camera or serial details, or an author name.</td>
<td><strong>HEIC Write (defensive)</strong><br>HEIC writing is done defensively, with unsupported layouts refused without modifying the file.</td>
</tr>
<tr>
<td><strong>Maps (CARTO &amp; Esri)</strong><br>Carto street map or Esri satellite with labels.</td>
<td><strong>Native Android 9+ Preview &amp; Precision Matte UI</strong><br>Native Android 9+ HEIC/HEIF preview and the Precision Matte interface in light and dark.</td>
</tr>
</table>

## Screenshots

<table align="center">
<tr>
<td align="center" width="33%"><img src="docs/screens/home-light.png?v=1.0.0" width="220" alt="Home with recent files as tiles" /><br><sub><b>Home · recent files</b></sub></td>
<td align="center" width="33%"><img src="docs/screens/photo-light.png?v=1.0.0" width="220" alt="Photo with privacy check and map" /><br><sub><b>Photo · privacy check and map</b></sub></td>
<td align="center" width="33%"><img src="docs/screens/mp3-light.png?v=1.0.0" width="220" alt="MP3 editor, light" /><br><sub><b>MP3 editor · light</b></sub></td>
</tr>
<tr>
<td align="center" width="33%"><img src="docs/screens/mp3-dark.png?v=1.0.0" width="220" alt="MP3 editor, dark" /><br><sub><b>MP3 editor · dark</b></sub></td>
<td align="center" width="33%"><img src="docs/screens/batch-dark.png?v=1.0.0" width="220" alt="Batch tiles, dark" /><br><sub><b>Batch tiles · dark</b></sub></td>
<td align="center" width="33%"><img src="docs/screens/gps-sheet-dark.png?v=1.0.0" width="220" alt="Pin a location on the map" /><br><sub><b>Pin a location on the map</b></sub></td>
</tr>
</table>

<sub>Screenshots use made-up sample data and stand-in map tiles, rendered from the 1.0.0 interface.</sub>

## New in 1.0.0
- **Precision Matte** interface in light and dark.
- **Privacy Check**: see at a glance whether a file carries GPS, camera or serial details, or an author name.
- **HEIC writing**, done defensively (see the limits below).
- **Maps**: Carto street map (dark in dark mode) or Esri satellite with labels, full screen, pinch zoom, copy coordinates.
- **Tiles** view for Recent and Batch, and **swipe** between Details, Info and Batch.

Also: Safe to Share, Batch edit with presets and ZIP output, copy / paste metadata, Open with / Share to Metra, English and Indonesian.

## Supported formats

| File | Support |
| --- | --- |
| JPEG, PNG, WebP | Edit EXIF / XMP fields, remove all, Safe to Share. PNG also has free-form text tags. |
| HEIC / HEIF | Native Android 9+ preview (HEIC/HEIF); Camera RAW preview fallback when an embedded or decodable preview is available; Android 8 and earlier may need another app or have no preview. Edit EXIF fields, remove location, remove all, Safe to Share, for supported layouts. |
| AVIF, JPEG XL, GIF | Read-only. |
| TIFF, DNG, NEF, ARW, CR2, ORF, RW2 | Edit copy-on-write, with optional XMP sidecar. |
| CR3, RAF, PEF | Preview and read-only. |
| MP3, M4A, AAC, FLAC, OGG, Opus, WAV, AIFF (via `lofty`) | Edit tags, album cover and custom tags. |
| MP4, M4V, MOV, 3GP | Edit common tags, media dates and GPS. |
| AVI, WMV, WMA / ASF | Read-only. |
| DOCX, XLSX, PPTX, ODT, ODS, ODP, PDF | Read, edit and remove document properties. Encrypted or signed files are read-only. |
| Any file | File info, SHA-256, header bytes (hex), timestamps, read-only flag. |

<details>
<summary><strong>HEIC limits</strong></summary>

- The file needs an existing EXIF item. Metra does not add one.
- A change that fits is written in place. A larger one is appended only when the image data (`mdat`) is the last box.
- Image sequences, embedded video, split or `idat`-stored metadata and other unusual layouts are refused with a message. The file is not modified.
- Keep a copy (the default) and check the result in your gallery, since HEIC writers differ between phones.

</details>

## Privacy and security
Files are processed on your device and never uploaded. Metra uses the network only for **Check for updates** (GitHub Releases) and for **map tiles** (CARTO, Esri) while a map is shown, including the preview for a file that has a location. Those servers see your IP address and the area shown. **Open in Maps** hands the coordinates to another app when you tap it. Details: [SECURITY.md](SECURITY.md).

Edits happen on a working copy, **Save a copy** is the default, and unknown metadata is kept unless you ask to remove it.

## Install, update and verify
1. Download `Metra-vX.Y.Z.apk` and its `.sha256` file from **Releases**.
2. Verify, in the same folder: `sha256sum -c Metra-v1.0.0.apk.sha256`
3. Install the APK. Updates install over the old version when signed with the same key.

**Obtainium:** add this repository's URL; it follows GitHub Releases.

<details>
<summary><strong>Build</strong></summary>

You need Node, Rust (see `rust-version` in `src-tauri/Cargo.toml`), the Android SDK and NDK.

```bash
npm install
npm run icons                 # generate icons from app-icon.png
npm run android:init
python3 scripts/patch_android.py
npm run android:build         # arm64 APK
cargo test --lib --manifest-path src-tauri/Cargo.toml
npm run preview               # UI only, in a browser with a mock backend
```

The release build is defined in `.github/workflows/build-apk.yml`; see [docs/UPDATING.md](docs/UPDATING.md).

```
src/         UI (vanilla HTML/CSS/JS); preview.js is the browser-only mock
src-tauri/   Rust metadata engines, import/export
scripts/     Android patch (intent filters, Kotlin bridge) and preview server
branding/    logo and launcher icons
docs/        roadmap, release guide, screenshots
```

</details>

<details>
<summary><strong>Known limits</strong></summary>

- Recent keeps access only when the file provider allows it.
- For full GPS/EXIF, pick photos from **Files → Internal storage**.
- Editing JPEG/PNG/WebP/HEIC EXIF drops the EXIF thumbnail.
- Files over 512 MB are refused (HEIC writing: 256 MB). Covers must be JPEG/PNG up to 15 MB.

</details>

## The honest part
A personal side project, built with AI help and tested with unit tests, but not professionally audited. No warranty: keep backups of anything precious.

More: [CHANGELOG](CHANGELOG.md) · [ROADMAP](docs/ROADMAP.md) · [DESIGN](DESIGN.md). Issues and pull requests are welcome.

## Credits
Created by [@z4aaare](https://github.com/z4aaare), with help from Claude, Gemini and GitHub Copilot. Built with [Tauri](https://tauri.app) and [`lofty`](https://crates.io/crates/lofty). [MIT](LICENSE) © 2026 Metra contributors.

## 🇮🇩 Singkatnya
Metra adalah editor metadata untuk Android: foto (termasuk HEIC untuk susunan file yang didukung) dan RAW, audio, video, serta dokumen. Semua file diproses di ponsel. Internet hanya dipakai untuk cek pembaruan dan memuat peta.
