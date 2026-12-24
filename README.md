<div align="center">

<img src="branding/logo.svg" width="96" alt="Metra logo" />

# Metra

**See and clean up what your files say about you, right on your phone.**

<img alt="Version 1.0.0" src="https://img.shields.io/badge/Version-1.0.0-2563EB?style=flat-square&labelColor=0F172A" />
<img alt="Android 7.0+ arm64" src="https://img.shields.io/badge/Android-7.0%2B%20(API%2024%2B%2C%20arm64)-16A34A?style=flat-square&labelColor=0F172A" />
<img alt="MIT license" src="https://img.shields.io/badge/License-MIT-64748B?style=flat-square&labelColor=0F172A" />
<img alt="Offline-first" src="https://img.shields.io/badge/Offline--first-0F766E?style=flat-square&labelColor=0F172A" />
<img alt="Download latest APK" src="https://img.shields.io/badge/Download-Latest%20APK-2563EB?style=flat-square&labelColor=0F172A" />

[**Download APK**](../../releases/latest) · [Changelog](CHANGELOG.md) · [Roadmap](docs/ROADMAP.md) · [Security](SECURITY.md)

</div>

> [!NOTE]
> Open source, no ads, no analytics, no account. Your files are processed on the device.

| | |
| --- | --- |
| 🛡️ **Privacy Check**<br />See at a glance whether a file carries GPS, camera or serial details, or an author name. | 🖼️ **HEIC Write**<br />Edit or strip EXIF for supported layouts. Anything unusual is refused and left untouched. |
| 🗺️ **Maps**<br />Keyless Esri street, dark and satellite maps with labels, full screen and pin picking. | ✨ **Precision Matte &amp; Native Preview**<br />Calm light and dark UI, with Android decoding for HEIC and a Camera RAW fallback. |

Also: Safe to Share, batch edit with presets and ZIP output, copy / paste metadata, Open with / Share to Metra, English and Indonesian.

## Screenshots

<table align="center">
  <tr>
    <td align="center" width="33%"><img src="docs/screens/home-light.png?v=1.0.0" width="220" alt="Recent tiles" /><br /><sub><b>Recent tiles</b></sub></td>
    <td align="center" width="33%"><img src="docs/screens/photo-light.png?v=1.0.0" width="220" alt="Privacy Check &amp; map" /><br /><sub><b>Privacy Check &amp; map</b></sub></td>
    <td align="center" width="33%"><img src="docs/screens/mp3-light.png?v=1.0.0" width="220" alt="Audio tags" /><br /><sub><b>Audio tags</b></sub></td>
  </tr>
  <tr>
    <td align="center" width="33%"><img src="docs/screens/mp3-dark.png?v=1.0.0" width="220" alt="Dark mode" /><br /><sub><b>Dark mode</b></sub></td>
    <td align="center" width="33%"><img src="docs/screens/batch-dark.png?v=1.0.0" width="220" alt="Batch edit" /><br /><sub><b>Batch edit</b></sub></td>
    <td align="center" width="33%"><img src="docs/screens/gps-sheet-dark.png?v=1.0.0" width="220" alt="Full-screen pin" /><br /><sub><b>Full-screen pin</b></sub></td>
  </tr>
</table>

<p align="center"><sub>Made-up sample data and stand-in map tiles, rendered from the 1.0.0 interface in a browser.</sub></p>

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

## Privacy and security

Files are processed on your device and never uploaded. Metra uses the network only for **Check for updates** (GitHub Releases) and for **map tiles** (Esri) while a map is shown, including the preview for a file that has a location. Those servers see your IP address and the area shown. **Open in Maps** hands the coordinates to another app when you tap it. Details: [SECURITY.md](SECURITY.md).

Edits happen on a working copy, **Save a copy** is the default, and unknown metadata is kept unless you ask to remove it.

## Install, update and verify

1. Download `Metra-vX.Y.Z.apk` and its `.sha256` file from **Releases**.
2. Verify, in the same folder: `sha256sum -c Metra-v1.0.0.apk.sha256`
3. Install the APK. Updates install over the old version when signed with the same key.

**Obtainium:** add this repository's URL; it follows GitHub Releases.

## Technical details

<details>
<summary><b>Build</b></summary>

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
<summary><b>HEIC limits</b></summary>

- The file needs an existing EXIF item. Metra does not add one.
- A change that fits is written in place. A larger one is appended only when the image data (`mdat`) is the last box.
- Image sequences, embedded video, split or `idat`-stored metadata and other unusual layouts are refused with a message. The file is not modified.
- Keep a copy (the default) and check the result in your gallery, since HEIC writers differ between phones.

</details>

<details>
<summary><b>Known limits</b></summary>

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
