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
![Projek gabut](https://img.shields.io/badge/projek-gabut-orange)

<img src="docs/screens/mp3-light.png" width="230" alt="MP3 editor, light" />
<img src="docs/screens/photo-light.png" width="230" alt="Photo editor with stars and choices" />
<img src="docs/screens/mp3-dark.png" width="230" alt="MP3 editor, dark" />

</div>

## The honest part

- **This is a personal side project**, built out of a practical need: I wanted to see and edit a photo's or song's metadata straight from my phone, without a laptop or a pile of ad-filled apps. I work on it in my spare time. It is a **"projek gabut"** (a for-fun, boredom-driven side project), so it moves when I feel like it.
- **It is open source** under the MIT license. Read it, fork it, break it, fix it, PRs are welcome.
- **It was built with vibe coding.** Almost all of the code was written with AI help, mainly **Claude, Gemini and GitHub Copilot**, while I described what I wanted and tested the result. It has unit tests for the Rust side, but it has not been through a professional audit.
- **No warranty.** Metra changes files. It always works on a copy and saves a copy by default, but keep backups of anything precious.

## What it does

| File | You can edit |
| --- | --- |
| **JPEG** | ~47 fields: title, subject, rating (stars and percent), **tags as chips** (`;`-separated like Windows), comments, authors, copyright, dates, **orientation**, camera, lens, exposure, flash, white balance, GPS and more. Or remove everything. |
| **PNG** | The same fields, written to `eXIf` **and** XMP **and** standard `tEXt` keys so Windows Explorer and other readers agree. Plus your own free-form text keys. |
| **WebP** | The same fields through the RIFF `EXIF` and `XMP ` chunks. |
| **TIFF, DNG, RAW** (NEF, ARW, CR2, ORF, RW2) | The same fields, written **copy-on-write**: new IFDs are appended at the end of the file and one 4-byte pointer is flipped, so image data and MakerNotes never move. Optional **XMP sidecar** export. |
| **HEIC, AVIF, JPEG XL** | Read-only for now (see [ROADMAP](docs/ROADMAP.md) for why). |
| **MP3** | Title, artist, album, album artist, year, track, disc, genre, composer, comment, lyrics, copyright, publisher, BPM, key, ISRC and more, plus the **album cover** (add, change, remove). |
| **Any file** | File info, SHA-256, modified/accessed time, read-only flag. |

Also in 0.4.0: **Remove location** in one tap (GPS only, everything else stays), **Resume** an unfinished edit after Android kills the app, **Batch edit** (Authors, Copyright, Tags, ...), **Open with / Share to Metra**, a map that shows an **offline state** and loads itself when you are back online, **English and Indonesian** (follows your phone, override in Settings), **presets**, tap-to-zoom preview with pinch-zoom at your fingers, automatic **light / dark** theme, and an Android back button that behaves.

Not supported (yet): writing HEIC/AVIF/JXL, PDF/MP4/FLAC/M4A tags, digital signatures and certificates (out of scope).

## Safe by design

- Edits happen on a **working copy**. Your original is untouched until you choose to overwrite.
- **Save a copy** is the default. If Android refuses to overwrite the original, Metra asks where to save a copy instead.
- Everything runs **on your device**. The only network use is the optional OpenStreetMap preview.
- Unknown EXIF/ID3 data in your file is **kept**, only the fields you change are rewritten.

## Get the app

No local setup needed, GitHub builds the APK for you:

1. Push to `main`, or open **Actions → Build APK → Run workflow**.
2. Download `Metra-apk` from the run (or from **Releases** if you pushed a tag like `v0.4.0`).
3. Install `Metra.apk` on an arm64 Android phone (Android 7+).

The build is arm64-only and size-optimised (LTO, `opt-level = "s"`, stripped, minified) and signed.
It uses a throwaway signing key by default, so to **update over an installed copy** create a permanent key once:

```bash
keytool -genkeypair -keystore metra.jks -alias metra -keyalg RSA -keysize 2048 -validity 10000
base64 -w0 metra.jks   # paste into the ANDROID_KEYSTORE_B64 secret
```

Repo → Settings → Secrets → Actions: `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`. Never commit the `.jks`.

Updates install **over the existing app** when the same key is used, the `identifier` stays `dev.metra.editor` and the version goes up (0.4.0 uses `versionCode` 4000, above 0.3.2's 3002). CI runs `cargo test` and prints the APK size on every build (target ≤ 12 MB, hard cap 15 MB).

### Publish a release

```bash
# bump "version" in package.json, src-tauri/Cargo.toml and src-tauri/tauri.conf.json, add a section to CHANGELOG.md, then:
git tag v0.4.0 && git push origin v0.4.0
```

GitHub builds the APK and creates the Release for you, using the matching `## [0.4.0]` section of [CHANGELOG.md](CHANGELOG.md) as the notes.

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

- The picker on Android gives read-only access, so overwriting the original may be blocked (use **Save a copy**).
- For full GPS/EXIF, pick photos from **Files → Internal storage**. Android hides GPS for files opened from Photos or Recent.
- Android may ignore timestamp changes on files saved into other apps' folders.
- Editing JPEG/PNG/WebP EXIF drops the embedded thumbnail and copies MakerNote as-is. TIFF/RAW edits keep both, because nothing is moved.
- Each TIFF/RAW save leaves the previous IFD as unused bytes in the file (a few hundred bytes per save).
- Files opened with **Open with / Share to Metra** are copies, so they can only be saved as a copy.
- Batch edit on Android saves copies to `Downloads/Metra` (Android 10+) or hands them to the share sheet.
- Error messages from the Rust side are English only.
- The Android intent/Kotlin parts are patched in by CI and could not be tested on a device when 0.4.0 was written. Please report anything odd.
- Files over 512 MB are refused. Covers must be JPEG/PNG up to 15 MB.
- "Auto" theme follows the phone's setting through the system WebView. If your phone does not report it, choose Light or Dark in Settings.

## More docs

- [CHANGELOG.md](CHANGELOG.md) – every release
- [docs/UPDATING.md](docs/UPDATING.md) – how to ship an update
- [docs/ROADMAP.md](docs/ROADMAP.md) – what is done and what is next (M4A/FLAC via `lofty` in 0.5.0, HEIC writing, PDF…)
- [DESIGN.md](DESIGN.md) – design tokens and UX review

## Contributing

Gabut projects are best when they are shared. Open an issue, send a PR, or just fork it. No CLA, no ceremony.

## License

[MIT](LICENSE) © 2026 Metra contributors. Built with [Tauri](https://tauri.app), [`id3`](https://crates.io/crates/id3) and a lot of vibes (and Claude, Gemini and GitHub Copilot).

---

## 🇮🇩 Singkatnya

Metra adalah editor metadata untuk Android: ubah EXIF/XMP foto (JPEG, PNG, WebP, TIFF/RAW: penulis, hak cipta, tag, tanggal, kamera, GPS) dan tag MP3 (judul, artis, album, **cover album**, lirik, dan lainnya) langsung dari HP. Dibuat karena butuh: ingin lihat dan ubah metadata tanpa harus buka laptop. Ini **projek gabut** yang dikerjakan di waktu luang, **open source** (MIT), dan **dibuat dengan vibe coding** bersama AI (Claude, Gemini, dan GitHub Copilot). Ada tombol **Hapus lokasi** satu ketukan, **edit massal**, **lanjutkan editan** setelah aplikasi tertutup, dan antarmuka **Bahasa Indonesia**. Perubahan selalu dikerjakan di salinan dulu, tapi tetap simpan cadangan file pentingmu. PR dan fork sangat boleh.
