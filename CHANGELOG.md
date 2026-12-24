# Changelog

All notable changes to Metra. Format based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), versions follow [SemVer](https://semver.org/).

## [1.0.0] - 2026-12-24

First stable release. Android only.

### Added
- HEIC: edit fields, remove location, Remove all and Safe to Share, for supported file layouts. Unsupported layouts are refused and left unchanged.
- Native Android 9+ HEIC/HEIF preview decoding plus Camera RAW preview fallback, with safe app-storage path checks.
- Appearance settings for Docked/Floating, optional Glass, and an optional open-file background image.
- Privacy Check pills above Details, and a Copy coordinates button.
- List / Tiles views for Recent and Batch.
- Swipe left or right to move between Details, Info and Batch.
- `SECURITY.md` and GitHub issue templates.

### Changed
- New "Precision Matte" interface: flat surfaces, hairline borders, new dark and light palettes, matching system bars.
- Maps use Carto Voyager (Dark Matter in dark mode); Satellite is Esri imagery with Carto labels. The Details preview is the same viewer as Pin on map, replacing the OpenStreetMap embed.
- The content security policy no longer allows OpenStreetMap hosts.

### Removed
- Sample files ("or try a sample") and the blurred photo backdrop.

### Fixed after device QA
- Maps use keyless Esri tiles (street, dark gray and imagery with place labels); CARTO was removed.
- The maximized map now covers the whole screen, with a clear close button.
- Embedded RAW previews follow the file's orientation, including the Android decoder fallback.
- RAW files show a short format label (for example `RAW (DNG)`) instead of the MIME type.
- Destructive buttons such as Discard have a calm red treatment.
- Settings spacing and grey bands, and Floating dock clearance, selection pill and header.

## [0.9.2] - 2026-12-23

### Added
- Pin map: maximize to full screen, pinch and double-tap zoom, Map / Satellite (Esri World Imagery) switch.
- Details shows a newly applied location right away, marked "Not saved yet".

### Changed
- Dock order is Details, Info, Batch.
- Android opens files with its own document picker so access can be kept.

### Fixed
- Recent files no longer expire after a restart when the provider allows lasting access; items that fail to open offer "Remove from Recent".
- A file could show an unsaved change right after opening when a timestamp had zero seconds.

## [0.9.1] - 2026-12-23

### Added
- Location sheet has two modes: Manual (offline) and Pin on map (OpenStreetMap tiles, online only).
- Confirmation before leaving Metra with Back.
- `AC-3` monochrome themed icon (Android 13+) and `#0F172A` splash screen.

### Fixed
- Invalid coordinates are highlighted and block saving, both in the location sheet and in Details.
- System bar icons follow the in-app theme.

## [0.9.0] - 2026-12-23

### Added
- Add or change the GPS location (latitude, longitude, optional altitude) by typing coordinates, offline.
- Back returns from Batch / Info to Details before leaving the app.
- SHA-256 checksum attached to each release.

### Changed
- Metadata writers save through a `.metra-tmp` file and rename it over the original.

### Fixed
- Changing a JPEG location no longer leaves the old coordinates in XMP.

## [0.8.2] - 2026-12-23

### Highlights (0.8.0–0.8.2)
- New logo, flatter visuals, sliding selection pill with hold-and-drag.
- Copy / paste metadata, strip templates, preset export / import, field search, app shortcuts.
- Tidier Settings and tools, and more reliable Share to Metra.

### Changed
- Tidier copy / paste and Strip buttons.
- Preset categories fit on one row; Settings is grouped into four sections.
- Smooth zoom animation for the Lightbox buttons and double-tap.
- Album cover opens in the Lightbox when tapped.
- The location permission prompt notes that some files have no location data.

### Fixed
- The sliding pill no longer drifts outside its bar while held or dragged.
- Sharing to Metra while it is already open loads the file the first time.

## [0.8.1] - 2026-12-23

### Added
- Sliding selection pill on every segmented control and preset category bar.
- Hold-and-drag (scrubbing) on the dock, segmented controls and non-scrolling category bars; the choice applies on release.
- Copy / paste metadata between files, with per-field selection.
- Preset export / import as JSON.
- Search box to filter fields in Details.
- Strip templates: Social Media, Work / Document, GPS Only.
- Manual "Check for updates" (no network request until tapped) and an About section.
- Android app shortcuts: Open file, Batch, Settings.

### Changed
- New blended dark palette; the top bar now uses the same glass as cards and the dock.

### Fixed
- Accordions no longer jump when tapped quickly; an in-flight animation reverses from its current height.

## [0.8.0] - 2026-12-22

### Added
- New AC-3 logo and launcher icon.
- Sliding glass tab indicator, smooth expand/collapse, and swipe-down-to-dismiss bottom sheets.

### Changed
- Flatter visuals: tighter radii, no colored glows, more opaque top bar, tabular monospace for technical values.
- Safe to Share now spells out what is removed and what is kept.
- Recent marks items whose file access may have expired.

### Fixed
- Extra space above the content (safe-area inset applied twice).
- The media location prompt appears at most once per session and no longer pops up when entering Batch.

## [0.7.2] - 2026-12-22

### Highlights (0.7.0–0.7.2)
- Android-only metadata editing for photos, RAW, audio, video and documents.
- Improved Lightbox, Batch workflow, media-location handling and integrated Raw/Hex tools.
- Safe copy/export, presets and multilingual EN/ID experience.

### Changed
- Disabled WebView UI zoom while preserving pinch and pan zoom in the photo Lightbox.
- Hidden media-location permission prompts and banners when GPS is already readable.
- Moved Raw / Custom tags to the top of Info and added a copyable Hex / header-byte view below Timestamps.
- Updated Android WebView patch detection for older projects.

## [0.7.1] - 2026-12-22

### Added
- Long-press a Recent item for a quick preview (thumbnail, name, format, size, location status).
- Media location permission row in Settings, and "Don't ask again" on the prompt.
- Copy and Copy all for custom tags.

### Changed
- The Raw tab is now a collapsible section in Info; the dock always has three tabs.
- "Later" on the permission prompt now only dismisses it until the next photo or video.

### Fixed
- Files shared to Metra reload automatically once media location is allowed.
- The title and Recent show the original file name.
- Settings scrolls to the bottom and Activity is no longer squashed.

## [0.7.0] - 2026-12-22

### Added
- Document metadata (read, edit, remove) for DOCX, XLSX, PPTX, ODT, ODS, ODP and PDF, plus a `Document` preset category.
- "Safe to Share" preset for JPEG, PNG and WebP: removes location, device and serial information and hidden vendor data, keeps Date taken.
- Two-step `ACCESS_MEDIA_LOCATION` prompt (shown only when a photo or video is opened) and a banner in Details.
- Export folder setting (Android folder picker) and file name patterns `_edited`, `_clean`, `_date`.
- Change summary before saving, and a "Saved" sheet with Share, Copy and Done.
- Local recent-files list with an on/off switch and Clear.
- Friendlier EN/ID error messages.

### Changed
- "Save a copy" and batch output now go to the export folder, by default `Documents/Metra` (batch used `Downloads/Metra`).

### Limitations
- Encrypted, signed or compressed-metadata PDFs are read-only, as are signed office documents.
- Names inside comments and tracked changes, and metadata of pictures embedded in documents, are not removed.
- Recent files may stop opening after the app restarts, because Android access to them can expire.

## [0.6.2] - 2026-12-22

### Fixed
- **Original GPS on Android 10+.** Request `ACCESS_MEDIA_LOCATION` and open shared `content://` image URIs with `MediaStore.setRequireOriginal` when available, falling back to the original URI if the request is unsupported or denied. This lets the original GPS metadata in JPG/DNG/RAW files remain readable.

### Highlights (0.6.0–0.6.2)
- Smart Batch with multi-file sharing, previews, metadata-cleaning keep options and ZIP output.
- Lightbox and Batch preview polish, plus Android sharing support for `video/*`.
- DNG/RAW preview support and broad image, audio and video metadata editing.

## [0.6.1] - 2026-12-22

### Improved
- **Lightbox & Batch preview polish.** A single tap fades the zoom controls and Batch info panel; double-tap zoom and pinch / pan gestures remain distinct. Batch previews use the same full-screen image sizing as regular previews, and the bottom dock fades while the Lightbox is open.
- Android `VIEW`, `SEND` and `SEND_MULTIPLE` intent filters now also accept `video/*`, including multi-video sharing to Batch.

## [0.6.0] - 2026-12-22

Smart Batch & Multi-File Flow. `versionCode` 6000, `identifier` (`dev.metra.editor`) unchanged.

### Added
- **Multi-file Share opens Batch.** `ACTION_SEND_MULTIPLE` intent filter (image/*, audio/*) added by `scripts/patch_android.py`. The bridge reads `EXTRA_STREAM` as a URI list (falls back to `ClipData`), removes duplicate URIs, copies each file to its own `incoming/<n>/` folder and reports unreadable ones. One shared file still opens **Details**; two or more switch to **Batch** and fill the queue. `ACTION_VIEW` and single `ACTION_SEND` are unchanged.
- **Batch preview.** In the Batch queue, tap a file name to open it in the Lightbox, tap **×** (now a 44 dp target) to remove it. The preview shows the full file name, format, size, date, camera / artist and **GPS: Yes / None**, uses the image / RAW preview or the cover art (otherwise a format tile), has **Prev / Next** and **Remove from Batch**, and revokes the image `blob:` URL on every file change and on close. New commands `cmd_peek_import` / `cmd_peek_clear` (one scratch copy in `work/pv`).
- **Keep when cleaning.** New **Remove all metadata** mode in Batch with keep toggles for Location, Camera / lens serial, Date, Camera & lens info, Copyright / Author / Artist and Rating & tags. Enforced in Rust (`write::clear_keep`, used by `cmd_batch_apply` through the new optional `clear` / `keep` arguments): values are read, everything is stripped, kept values are written back; one value that cannot be restored is reported, never silently dropped. A live one-line summary sits above **Apply**.
- **Batch output as `.zip`.** Choose *Separate files* (default) or *Save as .zip* (`Metra-batch-YYYYMMDD-HHMM.zip`, flat, no sub-folders). New `cmd_batch_zip` streams entries from disk into a temporary archive inside the working folder (no archive in RAM), sanitises names, adds `_2`, `_3` to duplicates and keeps the right extensions, then saves it as `application/zip` through `saveToDownloads` (or the save dialog on desktop). New crate `zip` with `default-features = false` (Stored only; no deflate, bzip2, zstd or aes).
- English and Indonesian strings for all of the above; Rust tests in `metadata/tests_060.rs`.

## [0.5.2] - 2026-12-21

### Improved
- **Batch presets** can now be managed directly from the Batch tab, with the selected preset's values previewed in the card.

## [0.5.1] - 2026-12-21

### Improved
- Presets can now be edited in place without creating duplicates. The preset form is clearly presented as **+ New preset**, and its category explains which file types display the preset.

## [0.5.0] - 2026-12-21

Complete Media Engine, Raw Tag Editor and Smart Presets. `versionCode` 5000, `identifier` (`dev.metra.editor`) unchanged.

### Added
- **Audio engine on `lofty`** (replaces `id3`): read and write tags for **MP3, M4A / M4B / MP4 audio, AAC, FLAC, OGG Vorbis, Opus, WAV and AIFF**, with cover art read / replace / remove where the format has it (FLAC uses its own picture blocks). MP3 now also has **Conductor, Mood, Rating (`POPM`, 1-5 stars) and Tags**; other formats keep Conductor, Mood and Tags too. Unknown frames, atoms and tags survive every save (native tag is split / merged, never rebuilt). Duration, bitrate, sample rate and channels are shown read-only under *Audio*. Tag-only or truncated MP3 files can still be edited.
- **MP4 / M4V / MOV / 3GP video**: common tags (Title, Subject, Comments, Authors, Copyright, Genre, Year, Program name), **Media created / modified** (patches `mvhd` in place) and **GPS** read / write / remove through the `©xyz` atom. *Remove location* and the `stripGps` queue work for video; when `moov` grows, every `stco` / `co64` chunk offset is shifted so playback stays intact. Duration and dimensions are shown read-only.
- **WMA / WMV / ASF and AVI**: full read of the ASF content description, extended attributes, duration and creation date, and of the AVI `INFO` list and main header. Marked **Read-only** in the UI with a badge.
- **Raw Tag Editor** (new *Raw* tab): add, edit and delete custom tags: `TXXX` (MP3 / WAV / AIFF / AAC), Vorbis comments (FLAC / OGG / Opus), freeform `----` atoms (M4A / MP4) and PNG `tEXt` / `iTXt` keys. New command `cmd_save_raw_tags` (limited to the working folder). Names are validated in Rust and everything shown is escaped with `esc()`.
- **Smart Presets**: categories **All / Image / Audio / Video** (one list to extend for *Document* in 0.6.0), **pin / unpin** (pinned presets first, kept in `localStorage`), and a preset picker in the **Batch** tab that applies a preset to all chosen files at once (typed fields override it). Existing 0.4.x presets are migrated as *All*.
- Uncompressed **8-bit RGB TIFF thumbnails** (`Compression = 1`, `Photometric = 2`, one or many strips) are used as RAW / DNG preview and converted to a small BMP, with no extra crate. This covers Android DNGs such as the Motorola Edge 60 Pro. RAW files without any preview now say **No embedded preview** (EN / ID).
- Format names: MP4 / M4V / QuickTime / 3GP Video, M4A / AAC / Opus / Ogg Vorbis / WAV / AIFF Audio, WMA / WMV / ASF / AVI. File info reads 64 header bytes so Ogg codecs can be told apart.

### Changed
- `cmd_save_mp3_tags` and `cmd_strip_mp3_tags` keep their names but accept any writable audio format. PNG text chunks are edited in the *Raw* tab (the *Add text field* button in Details is gone). Categories now also list Audio, Video, Other attributes and Other frames after More. The bottom dock shows *Raw* only for formats that have raw tags.
- Rust 1.89 or newer is required (`lofty` 0.26).

### Experiments and polish
- **Android scroll momentum reset** (`scripts/patch_android.py`): a `setOnTouchListener` in `onWebViewCreate` calls `flingScroll(0, 0)` on `ACTION_DOWN` and returns `false`. It is one isolated block with a comment; delete it to revert if it does not help on a real device (not testable in CI).
- Removed the leftover `-webkit-overflow-scrolling:auto` from `.bchips`; the browser-preview mock camera is now "Metra Test Camera".

### Tests
- 0.5.0 tests for every audio format round trip, MP3 Conductor / Mood / POPM / cover, FLAC picture blocks, raw tags for TXXX / Vorbis / freeform / PNG, MP4 `mvhd` dates and `©xyz` with moov before and after `mdat` (chunk offsets re-checked), tag + location + raw combined, ASF and AVI parsing, and DNG RGB thumbnails (1, 3 and 6 strips, unsupported layouts, subsampling).

## [0.4.2] - 2026-12-20

### Fixed
- **Scroll feel on Android**: no more double-flick that shoots past the content. `body` uses `overflow-x: clip`; the forced `overscroll-behavior-y` / `touch-action: pan-y` on `body` and `#view` are gone, the batch chips allow `pan-x pan-y`, and `-webkit-overflow-scrolling` is no longer forced on sheets and the log. Sheets still lock the page (`modal-open`). The WebView now uses `OVER_SCROLL_IF_CONTENT_SCROLLS` and hides its vertical scrollbar (CI patch).
- **Bottom dock is always active**: Batch (and Details · Batch · Info) can be used before any file is open. Details and Info show the clean "Open a file" empty state.
- **RAW preview** is found in more files: SubIFD lists of type `IFD` (13), previews that are not reachable through the IFDs (Sony ARW, Olympus ORF, Pentax PEF MakerNote previews) via a bounded head scan, zero padding of any length after the JPEG's end marker, and raw sensor strips are no longer read just to be rejected. Preview limit raised to 40 MB.

### Added
- Embedded JPEG preview for **Canon CR3** (`uuid` / `moov` boxes) and **Fujifilm RAF** (header pointers). Metadata of both stays read-only. `cmd_read_preview` is still limited to the working folder, and real read errors are now returned instead of swallowed; a file with no preview simply shows no preview card.
- Unit tests for RAF, CR3, MakerNote-style previews, SubIFD type 13 and padded JPEG ends.

### Docs
- `versionCode` 4002. `identifier` (`dev.metra.editor`) and the signing flow are unchanged.

## [0.4.1] - 2026-12-20

### Added
- **Batch tab** in the bottom dock (Details · Batch · Info): selected files show as horizontally scrollable chips (removable), with the shared fields and the Apply action. The home screen keeps its "Edit several files" button; Settings no longer has a Batch entry.
- **RAW preview**: the largest embedded JPEG of a TIFF / DNG / RAW file (IFD1 thumbnail tags, single JPEG strips in IFD0 and SubIFDs, RW2 `JpgFromRaw`) is shown through the new `cmd_read_preview`. Lossless-JPEG sensor data is never mistaken for a preview; with no preview the card stays hidden.
- Categories are listed in a fixed order: Description, Origin, Camera, Image, Advanced photo, GPS, Song, More, Legacy ID3v1, PDF Document, then any others.
- Credit to @z4aaare next to the version in Settings.

### Changed
- **Remove location** is now queued like Remove all: a banner with Undo, counted in the floating Save pill, kept in the crash-safe session, and only applied when you Save. The immediate popup is gone.

### Fixed
- Batch exports of files without an extension now get the right one (`photo` becomes `photo_edited.jpg`), and the MIME type is passed to Downloads.
- Slippery scroll and overshoot in sheets and choice lists (`modal-open` on `html` and `body`, `overscroll-behavior: contain`).
- Offline map showed a blank frame with a pin: Android now reports real connectivity (`isOnline()` plus a network callback), so the map hides while offline and loads again by itself. Needs the `ACCESS_NETWORK_STATE` permission, added by the CI patch.
- **Open in Maps** is flush right in the Location card.

### Docs
- README wording: "personal project" (Indonesian: "proyek pribadi").
- `versionCode` 4001. `identifier` (`dev.metra.editor`) and the signing flow are unchanged.

## [0.4.0] - 2026-12-19

### Added
- **More image formats** through one unified property model. Fields carry a `kind` (Text, Tags, Rating, Date, Number, Enum, Coordinate, Picture) and a canonical Windows-style id (`System.Photo.CameraModel`, ...), so the UI renders by kind with almost no per-format code.
  - **JPEG:** the existing ~45 fields plus **Orientation** and **RatingPercent** (kept in step with Rating, like Windows does). **Tags** are `;`-separated and shown as chips.
  - **PNG:** `eXIf` + XMP (`iTXt`) + `tEXt`, so Windows Explorer and other readers agree. Free-form text keys still work. Metadata chunks are placed before the image data and every other chunk is copied byte for byte.
  - **WebP:** read/write of the RIFF `EXIF` and `XMP ` chunks (a `VP8X` header is created when a simple file needs one).
  - **TIFF / DNG / RAW (NEF, ARW, CR2, ORF, RW2):** **copy-on-write IFDs**. New IFD0/Exif/GPS IFDs and data are appended at the end and the 4-byte IFD0 pointer is flipped last, so image data and MakerNotes never move. Optional **XMP sidecar** export. Big files are patched in place, not rewritten.
  - **HEIC / AVIF / JPEG XL:** read-only EXIF/XMP. Evaluated `little_exif`; writing risks corrupting ISO-BMFF item tables and adds to the APK size, so it is deferred (see `docs/ROADMAP.md`).
- **Remove location** in one tap: strips GPS only (EXIF GPS IFD and XMP `exif:GPS*`, also inside a JPEG's XMP segment) and keeps everything else, then offers Share (Android) or Save a copy.
- **Resume** an unfinished edit: the working copy and your unsaved field changes are saved to disk, and Metra offers to resume after Android kills it.
- **Batch edit**: pick several files and apply Authors, Copyright, Tags, Title and Comments in one pass. Empty fields never erase, and Tags are merged with each file's own tags. Results are listed per file.
- **Open with / Share to Metra**: `VIEW` and `SEND` intent filters for `image/*` and `audio/*`, patched into the manifest by CI, with a small Kotlin bridge that copies the incoming URI into the app cache.
- **English + Indonesian.** Follows the phone language (`navigator.language` starting with `id`), with a manual override in Settings like the theme.
- **Map offline state**: the draggable map shows "You are offline" instead of a broken frame and loads itself as soon as the connection is back.
- CI runs `cargo test` and prints the APK size (with a 12 MB target / 15 MB cap check) on every build.
- README now describes Metra as a personal side project and credits Claude, Gemini and GitHub Copilot.

### Fixed
- **Scrolling on Android WebView** is now done by the page itself (`html`/`window`) instead of the inner `#view` container.
- **Lightbox zoom** is anchored at the pinch midpoint, mouse cursor or double-tap point instead of always zooming to the centre. Edge clamping is kept, and the offset resets at 100%.
- TIFF/RAW width and height read correctly for LONG values and big-endian files.

### Changed
- Metadata saving goes through one `cmd_save_metadata` command for JPEG, PNG, WebP and TIFF/RAW. The older per-format commands remain.
- Version is `0.4.0` with Android `versionCode` 4000 (above 0.3.2's 3002), the `identifier` is unchanged and the signing steps are untouched, so it installs over 0.3.2.
- Audio via `lofty` is deferred to 0.5.0. MP3 editing is unchanged.

## [0.3.2] - 2026-12-17

### Fixed
- Scrolling was inconsistent. Several things made the page jump or lose touches:
  - After saving an MP3 the cover card disappeared for a moment and the page jumped up, then back down.
  - Groups you had opened closed again after every save (and when pressing Remove all / Undo), so the page suddenly got shorter.
  - The photo preview card appeared only after the image decoded and pushed everything down. The space is now reserved at once.
- Remove all / Undo no longer rebuilds the form, so text you already typed is kept.

### Changed
- The soft backdrop behind an opened picture is blurred once when the image loads instead of by a CSS filter on every frame (lighter on the GPU).

### Added
- **Smooth mode** in Settings: turns off backdrop blur, large shadows and the picture backdrop. It starts on automatically for phones that report 2 GB of RAM or less.
- `docs/UPDATING.md` (how to ship updates with GitHub Copilot) and `docs/ROADMAP.md` (plan for more formats).

## [0.3.1] - 2026-12-16

### Fixed
- Scrolling: scrolling now more comfort.
- Image Preview: Clamp zoomed image panning to viewport bounds and lock background scroll behind open overlays.
- Setting Menu: Fixed back menu scroll while open setting.
- App Context Menu: Disable context menu.
- Launcher icon: the "M" was far too big. It now has the same proportions as the logo inside the app and sits safely inside the adaptive-icon mask.
- Settings → Appearance: the selected theme (Auto / Light / Dark) is now clearly highlighted.

### Added
- This changelog. Pushing a `v*` tag now builds the APK and publishes a GitHub Release using the matching section of this file as the notes.

## [0.3.0] - 2026-12-16

### Added
- **MP3 editing, complete.** Title, artist, album, album artist, year, track, disc, genre, composer, comment, lyrics, copyright, publisher, BPM, key, ISRC, encoded by, subtitle, grouping and original artist. Existing ID3 data you do not touch is kept and the audio is never modified.
- **Album cover:** add, change or remove the embedded cover (JPEG/PNG, up to 15 MB), with a live preview and Undo before saving.
- **Star rating** control for photos (tap the same star again to clear).
- **Choice chips** replace drop-downs for options such as metering mode, flash and white balance.
- **Theme switch** in Settings: Auto (follows the phone), Light or Dark.
- Genre suggestions, multi-line fields for lyrics and comments.
- Android adaptive launcher icon (foreground, gradient background and monochrome layer for themed icons), copied explicitly in CI.
- New README (with screenshots and the honest "projek gabut, open source, vibe coded" note) and an MIT `LICENSE`.

### Changed
- Image viewer backdrop is now a light/dark frosted glass instead of near-black; the page backdrop behind an opened picture is brighter.
- Old ID3v1 data is shown read-only under "Legacy ID3v1". "Remove all" also works for MP3 tags.
- Sample MP3 now carries real ID3v2 tags.

### Fixed
- Shutter speed no longer shows raw fractions such as `400/100000 sec.`; it now reads `1/250 sec.`.

### Removed
- The Hex editor (tab, byte editor and its Rust commands) was removed to keep the app small and simple.

## [0.2.0] - 2026-12-15

### Added
- **Full JPEG EXIF editing.** Title, subject, rating, tags, comments, authors, copyright, date taken/acquired, camera maker/model, lens, F-stop, exposure, ISO, focal length, flash, white balance, resolution, GPS and more. Fields that are empty in the file are shown too, so you can fill them in. Unknown EXIF tags are kept.
- Date/time pickers for date fields and a decimal keypad for GPS values.
- **Map preview** (OpenStreetMap) for geotagged photos, plus "Open in Maps".
- **Save** button always visible in the header, and a **Close file** button that asks before discarding changes.
- New logo (in-app and launcher source).
- Design tokens for radius and spacing, and `DESIGN.md` with a UX review and a 5-task usability script.

### Changed
- Scroll position is remembered per tab and survives saving.
- The dock and the Save pill hide while the on-screen keyboard is open.
- Empty groups start collapsed and show filled/total counts.

### Fixed
- The dock could disappear after choosing a value in a drop-down.

## [0.1.0] - 2026-12-15

First release under the name **Metra**: a mobile-first rewrite of the MetaForge prototype.

### Added
- English UI with a simple liquid-glass design (light and dark), bottom navigation, bottom sheets, safe-area support and Android back-button handling.
- **Working-copy workflow:** files picked on Android (`content://`) are copied into the app, edited there, and exported with **Save a copy** (default) or **Overwrite original**. If Android blocks overwriting, Metra asks where to save a copy instead.
- Image preview with tap-to-zoom (pinch, double-tap), generated through a binary IPC command.
- PNG text fields and MP3 ID3v1 saving wired to the UI; "Remove all metadata" with Undo for JPEG, PNG and MP3.
- Presets (for example a copyright preset) that only fill fields the format can store.
- Native date/time pickers for timestamps and a read-only toggle.
- GitHub Actions workflow that builds a small, signed, arm64-only release APK.
- Unit tests for the Rust backend, a browser preview with a mock backend, `.gitignore` and README.

### Changed
- Renamed MetaForge to Metra (app id `dev.metra.editor`) and translated all backend messages to English.
- Release profile tuned for size (LTO, `opt-level = "s"`, `panic = "abort"`, stripped); unused plugins and permissions removed; stricter content-security policy.
- Searching bytes streams the file in chunks instead of loading it all into memory.

### Fixed
- Android could not open files at all (the backend only understood normal paths).
- Fields that cannot be written (EXIF at the time) were shown as editable; they are now read-only.
- Image preview was missing in the native app.
- Sample JPEG/DNG buttons produced a plain binary file in the native app.

### Removed
- Google Maps iframe, unicode tab icons and the duplicate JavaScript EXIF/ID3 parsers.

## [Prototype] - MetaForge (before Metra)

Baseline this project started from.
- Indonesian desktop-style UI with four tabs (Metadata, Properties, Hex, Lab).
- Tauri 2 + Rust backend for file properties, PNG text, JPEG comment, MP3 ID3v1 and a hex editor.
- Browser preview built on JavaScript copies of the EXIF/ID3 parsers.
- Debug APK workflow.
- Known gaps at that time: no Android file access, EXIF fields looked editable but were not saved, no image preview in the native app.
