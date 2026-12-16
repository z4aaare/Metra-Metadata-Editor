<div align="center">

<img src="branding/logo.svg" width="96" alt="Metra logo" />

# Metra

**A tiny, pretty metadata editor for Android.**
Edit EXIF, ID3 tags and album covers on your phone. No account, no cloud, no ads.

![License: MIT](https://img.shields.io/badge/license-MIT-6366f1)
![Tauri 2](https://img.shields.io/badge/Tauri-2-24c8db)
![Rust](https://img.shields.io/badge/Rust-backend-dea584)
![Android](https://img.shields.io/badge/Android-arm64-3ddc84)
![Open source](https://img.shields.io/badge/open%20source-yes-brightgreen)
![Vibe coded](https://img.shields.io/badge/vibe%20coded-with%20AI-ff69b4)
![Projek gabut](https://img.shields.io/badge/projek-gabut-orange)

<img src="docs/screens/mp3-light.png" width="230" alt="MP3 editor, light" />
<img src="docs/screens/photo-light.png" width="230" alt="Photo editor with stars and choices" />
<img src="docs/screens/mp3-dark.png" width="230" alt="MP3 editor, dark" />

</div>

## The honest part

- **This is a "projek gabut"** (a for-fun, boredom-driven side project). It exists because I wanted it to, not because it is a product.
- **It is open source** under the MIT license. Read it, fork it, break it, fix it, PRs are welcome.
- **It was built with vibe coding.** Almost all of the code was written by an AI (Claude & Gemini) while I described what I wanted and tested the result. It has unit tests for the Rust side, but it has not been through a professional audit.
- **No warranty.** Metra changes files. It always works on a copy and saves a copy by default, but keep backups of anything precious.

## What it does

| File | You can edit |
| --- | --- |
| **JPEG** | Title, subject, rating (stars), tags, comments, authors, copyright, dates, camera, lens, exposure, flash, white balance, GPS and more. Or remove everything. |
| **MP3** | Title, artist, album, album artist, year, track, disc, genre, composer, comment, lyrics, copyright, publisher, BPM, key, ISRC and more, plus the **album cover** (add, change, remove). |
| **PNG** | Any text field, add your own. |
| **Any file** | File info, SHA-256, modified/accessed time, read-only flag. |

Also: location **map preview** for geotagged photos, **presets** (e.g. your copyright), tap-to-zoom image preview, automatic **light / dark** theme (or pick one), and an Android back button that behaves.

Not supported (yet): RAW/TIFF writing, PDF/MP4/FLAC tags, HEIC. RAW/TIFF fields are shown read-only.

## Safe by design

- Edits happen on a **working copy**. Your original is untouched until you choose to overwrite.
- **Save a copy** is the default. If Android refuses to overwrite the original, Metra asks where to save a copy instead.
- Everything runs **on your device**. The only network use is the optional OpenStreetMap preview.
- Unknown EXIF/ID3 data in your file is **kept**, only the fields you change are rewritten.

## Get the app

No local setup needed, GitHub builds the APK for you:

1. Push to `main`, or open **Actions → Build APK → Run workflow**.
2. Download `Metra-apk` from the run (or from **Releases** if you pushed a tag like `v0.1.0`).
3. Install `Metra.apk` on an arm64 Android phone (Android 7+).

The build is arm64-only and size-optimised (LTO, `opt-level = "s"`, stripped, minified) and signed.
It uses a throwaway signing key by default, so to **update over an installed copy** create a permanent key once:

```bash
keytool -genkeypair -keystore metra.jks -alias metra -keyalg RSA -keysize 2048 -validity 10000
base64 -w0 metra.jks   # paste into the ANDROID_KEYSTORE_B64 secret
```

Repo → Settings → Secrets → Actions: `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`. Never commit the `.jks`.

### Publish a release

```bash
# bump "version" in package.json, src-tauri/Cargo.toml and src-tauri/tauri.conf.json, add a section to CHANGELOG.md, then:
git tag v0.3.1 && git push origin v0.3.1
```

GitHub builds the APK and creates the Release for you, using the matching `## [0.3.1]` section of [CHANGELOG.md](CHANGELOG.md) as the notes.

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
src/         UI: index.html, styles.css, app.js, logo.svg (preview.js = browser-only mock)
src-tauri/   Rust: EXIF writer, ID3 editing, file import/export, properties
branding/    Logo sources and Android adaptive launcher icon
docs/        Screenshots
DESIGN.md    Design tokens, UX review and a 5-task usability script
```

## Known limits

- The picker on Android gives read-only access, so overwriting the original may be blocked (use **Save a copy**).
- For full GPS/EXIF, pick photos from **Files → Internal storage**. Android hides GPS for files opened from Photos or Recent.
- Android may ignore timestamp changes on files saved into other apps' folders.
- Editing JPEG EXIF drops the embedded thumbnail. MakerNote is copied as-is.
- Files over 512 MB are refused. Covers must be JPEG/PNG up to 15 MB.
- "Auto" theme follows the phone's setting through the system WebView. If your phone does not report it, choose Light or Dark in Settings.

## More docs

- [CHANGELOG.md](CHANGELOG.md) – every release
- [docs/UPDATING.md](docs/UPDATING.md) – how to ship an update
- [docs/ROADMAP.md](docs/ROADMAP.md) – plan for more file formats (M4A, FLAC, DNG, PDF…)
- [DESIGN.md](DESIGN.md) – design tokens and UX review

## Contributing

Gabut projects are best when they are shared. Open an issue, send a PR, or just fork it. No CLA, no ceremony.

## License

[MIT](LICENSE) © 2026 Metra contributors. Built with [Tauri](https://tauri.app), [`id3`](https://crates.io/crates/id3) and a lot of vibes.

---

## 🇮🇩 Singkatnya

Metra adalah editor metadata untuk Android: ubah EXIF foto (author, copyright, tanggal, kamera, GPS) dan tag MP3 (judul, artis, album, **cover album**, lirik, dan lainnya) langsung dari HP. Ini **projek gabut**, **open source** (MIT), dan **dibuat dengan vibe coding** bersama AI. Perubahan selalu dikerjakan di salinan dulu, tapi tetap simpan cadangan file pentingmu. PR dan fork sangat boleh.
