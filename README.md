<div align="center">

<img src="branding/logo.svg" width="96" alt="Metra logo" />

# Metra

**A tiny, pretty metadata editor for Android.**
Edit EXIF, XMP, ID3 tags and album covers on your phone. No account, no cloud, no ads.

![License: MIT](https://img.shields.io/badge/license-MIT-6366f1)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db)
![Rust](https://img.shields.io/badge/Rust-backend-dea584)
![Android](https://img.shields.io/badge/Android-arm64-3ddc84)
![Open source](https://img.shields.io/badge/open%20source-yes-brightgreen)
![Vibe coded](https://img.shields.io/badge/vibe%20coded-with%20AI-ff69b4)
![Personal project](https://img.shields.io/badge/personal-project-orange)

<img src="docs/screens/home-light.png" width="230" alt="Home screen" />
<img src="docs/screens/mp3-light.png" width="230" alt="MP3 editor, light" />
<img src="docs/screens/photo-light.png" width="230" alt="Photo editor with stars and choices" />
<img src="docs/screens/mp3-dark.png" width="230" alt="MP3 editor, dark" />
<img src="docs/screens/batch-dark.png" width="230" alt="Batch tab, dark" />
<img src="docs/screens/gps-sheet-dark.png" width="230" alt="Edit location: pin on map" />

</div>

## The honest part

- **This is a personal side project**, built out of a practical need: I wanted to see and edit a photo's or song's metadata straight from my phone, without a laptop or a pile of ad-filled apps. I work on it in my spare time. It is a **personal project**, so it moves when I have time for it.
- **It is open source** under the MIT license. Read it, fork it, break it, fix it, PRs are welcome.
- **It was built with vibe coding.** Almost all of the code was written with AI help, mainly **Claude, Gemini and GitHub Copilot**, while I described what I wanted and tested the result. It has unit tests for the Rust side, but it has not been through a professional audit.
- **No warranty.** Metra changes files. It always works on a copy and saves a copy by default, but keep backups of anything precious.

## What it does

| File | Support |
| --- | --- |
| **JPEG, PNG, WebP** | Edit EXIF / XMP fields (title, rating, tags, authors, copyright, dates, orientation, camera, GPS…), remove all, Safe to Share. PNG also has free-form text tags. |
| **TIFF, DNG, camera RAW** (NEF, ARW, CR2, ORF, RW2) | Edit the same fields copy-on-write, with optional XMP sidecar. CR3, RAF, PEF: preview and read-only. |
| **HEIC, AVIF, JPEG XL, GIF** | Read-only. |
| **Audio** (MP3, M4A, AAC, FLAC, OGG, Opus, WAV, AIFF) via `lofty` | Edit tags, album cover and custom tags. |
| **Video** MP4, M4V, MOV, 3GP | Edit common tags, media dates and GPS. |
| **Video** AVI, WMV (and WMA/ASF) | Read-only. |
| **Office, OpenDocument, PDF** (DOCX, XLSX, PPTX, ODT, ODS, ODP, PDF) | Read, edit and remove document properties. Encrypted or signed files are read-only. |
| **Any file** | File info, SHA-256, header bytes, modified/accessed time, read-only flag. |

Also: **Edit Location** by typing coordinates (**Manual**) or **Pin on map** (Map or Satellite, fullscreen, pinch / double-tap zoom), **Batch** edit with presets, keep-when-cleaning and **ZIP** output, copy / paste metadata, Open with / Share to Metra, Recent files, English and Indonesian, light / dark theme.

## Safe by design

- Edits happen on a **working copy**. Your original is untouched until you choose to overwrite, and **Save a copy** is the default.
- Unknown metadata is **kept**; only the fields you change are rewritten.

## Privacy

- Files are edited on your device. Nothing is uploaded.
- **Pin on map** downloads tiles from OpenStreetMap or Esri (satellite), so those servers see your IP address and the area you view. **Manual** coordinate entry is fully offline.
- The location preview in Details loads an OpenStreetMap embed when online. "Open in Maps" and "Check for updates" contact Google Maps and GitHub only when tapped.

## Get the app

Download `Metra-vX.Y.Z.apk` from **Releases** (arm64, Android 7+). Each release also has a `.sha256` file; verify the download in the same folder:

```bash
sha256sum -c Metra-v0.9.2.apk.sha256
```

GitHub builds the APK on every push to `main` and every `v*` tag. See [docs/UPDATING.md](docs/UPDATING.md) for signing and releasing.

## Develop

```bash
npm install
npm run preview      # UI in a browser with a mock backend → http://localhost:5173
npm run icons        # once: generate icons from app-icon.png
npm run dev          # desktop app
npm run android:init && npm run android:dev    # needs Android SDK + NDK
cd src-tauri && cargo test --lib               # Rust tests
```

```
src/         UI: index.html, styles.css, app.js, i18n.js, logo.svg (preview.js = browser-only mock)
src-tauri/   Rust: EXIF/XMP writers, PNG/WebP/TIFF engines, ID3 editing, file import/export, properties
scripts/     preview server and the CI patch for Android intent filters + Kotlin bridge
branding/    Logo sources and Android adaptive launcher icon
docs/        Screenshots
DESIGN.md    Design tokens, UX review and a 5-task usability script
```

## Known limits

- Recent keeps access only when the file provider allows it. Items added by older versions may need to be picked again; Metra offers to remove the ones that no longer open.
- Overwriting the original can still be blocked by some providers (use **Save a copy**). Shared files are copies and can only be saved as copies.
- For full GPS/EXIF, pick photos from **Files → Internal storage**; Android can hide GPS elsewhere.
- Editing JPEG/PNG/WebP EXIF drops the embedded thumbnail. Each TIFF/RAW save leaves the previous IFD unused in the file.
- Files over 512 MB are refused. Covers must be JPEG/PNG up to 15 MB.
- Error messages from the Rust side are English only.

## More docs

- [CHANGELOG.md](CHANGELOG.md) – every release
- [docs/UPDATING.md](docs/UPDATING.md) – how to ship an update
- [docs/ROADMAP.md](docs/ROADMAP.md) – what is done and what is left for 1.0.0
- [DESIGN.md](DESIGN.md) – design tokens and UX review

## Contributing

Personal projects are best when they are shared. Open an issue, send a PR, or just fork it. No CLA, no ceremony.

## License

[MIT](LICENSE) © 2026 Metra contributors. Built with [Tauri](https://tauri.app), [`lofty`](https://crates.io/crates/lofty) and a lot of vibes (and Claude, Gemini and GitHub Copilot).

---

## 🇮🇩 Singkatnya

Metra adalah editor metadata untuk Android: foto dan RAW, audio, video, serta dokumen Office/ODF/PDF. Ada edit lokasi (ketik koordinat, atau taruh pin di peta/satelit), edit massal ke ZIP, dan antarmuka Bahasa Indonesia. Mode pin mengunduh peta dari OSM/Esri; mode manual sepenuhnya offline. Ini proyek pribadi, open source (MIT), dibuat dengan bantuan AI. Perubahan dikerjakan di salinan dulu, tetapi tetap simpan cadangan file pentingmu.
