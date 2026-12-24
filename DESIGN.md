# Metra design notes

## Precision Matte (1.0.0)
Flat matte surfaces, 1 px hairlines, one accent. About 60% canvas, 30% surface and elevated, 10% accent. No blur, no gradients, no card inside a card.

| Token | Dark | Light |
| --- | --- | --- |
| `--bg` canvas | `#0B0F19` | `#F5F6F8` |
| `--surface` | `#121826` | `#FFFFFF` |
| `--elev` | `#192233` | `#EEF1F5` |
| `--line` hairline | `rgba(255,255,255,.08)` | `rgba(15,23,42,.08)` |
| `--ink` | `#F2F5FA` | `#0F172A` |
| `--dim` muted | `rgba(242,245,250,.58)` | `rgba(15,23,42,.58)` |
| `--accent` | `#56A8FF` | `#1D72E8` |
| `--danger` / `--success` | `#F26D6D` / `#3ECF8E` | `#C93A3A` / `#0F8A5F` |
| `--on-accent` | `#06101F` | `#FFFFFF` |

`--on-accent` is dark in dark mode because white on `#56A8FF` is hard to read. Light `--danger` and `--success` are darkened for the same reason.

- Space: 4 / 8 / 12 / 16. Card padding 12–16. Radius: card 12, field 10, pill 999.
- Type: sentence case, weights 600 for headings. Technical values (coordinates, sizes, dates, hashes, hex) use the monospace stack with `tabular-nums`.
- Buttons: tonal by default, solid accent only for the primary action, text only for destructive ones. Targets are at least 44 px.
- Thumb zone: Save floats above the dock; the dock is a flat bar.
- Feedback: a drawn check mark on the Saved sheet; disabled by Smooth mode and `prefers-reduced-motion`.

Theme: Auto follows the phone; Settings can force Light or Dark (`data-theme` on `<html>`). Android system bars match `--bg` (`setBars()` in `scripts/patch_android.py`).

## Brand: AC-3
A bold "M" inside two focus corners. Themed icon: `branding/android/drawable/ic_launcher_monochrome.xml`. Splash: `#0F172A` with the same mark.

## Navigation
Dock order is **Details | Info | Batch**; the sliding pill and the slide direction follow it. A horizontal swipe on the content moves one tab (64 px minimum, twice as horizontal as vertical); it is ignored on maps, fields, segmented controls, the dock and while a sheet or viewer is open.

## Location sheet and exit guard
- Two modes: **Manual** (offline) and **Pin on map** with a Map / Satellite switch, 44 px controls and a maximize button.
- Back steps out one level: maximized map → sheet → Details → "Exit Metra?" (which warns about unsaved changes).
- Details shows the pending point with a "Not saved yet" badge.

## Heuristic review of the previous build and what changed
| Finding | Heuristic | Fix |
| --- | --- | --- |
| Save only appeared after an edit, so users could not find it | Visibility of system status, recognition over recall | Save icon always in the header; pill also shows the change count |
| No way to leave a file | User control and freedom | Close button; asks before discarding changes |
| EXIF rows looked editable but were not saved | Match between system and real world | Every EXIF field is now really written; unsupported ones are plain text |
| Dock and pill covered the field being typed in | Error prevention | Both hide while the keyboard is open |
| Scroll jumped to top on tab switch and after saving | Consistency, user control | Scroll position kept per tab and across saves |
| Hex editor was never used and cluttered the app | Minimalist design | Replaced by a small copyable header view in Info |
| Rating and long option lists were hard to read | Recognition over recall | Stars for rating, tappable chips for choices (tap again to clear) |
| Opened image sat on a near-black backdrop | Aesthetic and minimalist design | Plain canvas (1.0.0) |
| Map missing | Visibility | Tile map preview plus "Open in Maps" |

## 5-task usability script (no participants needed to start; run with 5 people)
1. Open a photo from your phone and find its GPS position. **Success:** map seen < 20 s.
2. Set Author and Copyright, then save a copy. **Success:** copy exists, original untouched.
3. Change an MP3 album name and cover, then save. **Success:** user finds Save without help.
4. Remove all metadata, then change your mind. **Success:** uses Undo.
5. Close the file and open another. **Success:** no lost edits, no confusion at the discard sheet.

Record per task: success, time, wrong taps, quotes. Fix anything that fails for 2 or more of 5 people first.
