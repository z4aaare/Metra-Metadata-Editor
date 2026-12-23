# Metra design notes

## Tokens (`src/styles.css`, `:root`)
| Tier | Tokens |
| --- | --- |
| Palette (light/dark) | `--accent --danger --ink --dim --bg1..3` |
| Surface | `--glass` (floating, blurred) · `--card` (flat, no blur) · `--field` · `--edge` · `--hi` · `--shadow` |
| Shape | `--r-card 22` · `--r-field 14` · `--r-pill 999` |
| Space | `--sp-1..4` = 4 / 8 / 12 / 16 |
| Backdrop | `--veil` (page) · `--lb` (image viewer) |
| Motion | `--ease`, disabled by `prefers-reduced-motion` |

Theme: Auto follows the phone; Settings can force Light or Dark (`data-theme` on `<html>`).

Rule: blur (`.glass`) only on header, dock and sheets. Everything else is `.card`, which keeps low-end phones smooth.
Components: `.btn` (primary / small / danger / ghost), `.icon-btn`, `.in` (input/select), `.card`, `.grp` (collapsible group), `.sheet`, `.chip`, `.switch`.

## Brand: AC-3
A bold "M" inside two focus corners. Themed icon: `branding/android/drawable/ic_launcher_monochrome.xml`. Splash: `#0F172A` with the same mark (`scripts/patch_android.py`).

## Dark mode: blend of palette A and 0.8.0
`--bg1 #10182b` · `--bg2 #1c2244` · `--bg3 #0c2c38` · `--accent #56a8ff` · `--ink #f0f4fa` · `--glass rgba(33,42,64,.78)`. Android system bars use `#10182b`.

## Navigation
Dock order is **Details | Info | Batch**; the sliding pill and the slide direction follow it.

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
| Opened image sat on a near-black backdrop | Aesthetic and minimalist design | Light/dark glass backdrop and a brighter page veil |
| Map missing | Visibility | OpenStreetMap preview plus "Open in Maps" |

## 5-task usability script (no participants needed to start; run with 5 people)
1. Open a photo from your phone and find its GPS position. **Success:** map seen < 20 s.
2. Set Author and Copyright, then save a copy. **Success:** copy exists, original untouched.
3. Change an MP3 album name and cover, then save. **Success:** user finds Save without help.
4. Remove all metadata, then change your mind. **Success:** uses Undo.
5. Close the file and open another. **Success:** no lost edits, no confusion at the discard sheet.

Record per task: success, time, wrong taps, quotes. Fix anything that fails for 2 or more of 5 people first.
