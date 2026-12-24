# How to ship an update

Your flow: get a new `metra-repo.zip` → let GitHub Copilot put it in the repo → the workflow builds the APK → you publish the release.
This file makes that flow safe and repeatable.

## 1. Every update zip contains
- the **whole repo** (not only changed files), without `.git`, `node_modules` or `src-tauri/target`
- a bumped version in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` (also `versionCode`), the `metra` entry only in `src-tauri/Cargo.lock`, and `app-version` in `src/index.html` (current: `1.0.0` / `10000`)
- a new section at the top of `CHANGELOG.md`
- `docs/UPDATE_DELETES.txt` **only when files were removed or renamed** (one path per line)

## 2. Prompt to give Copilot (copy/paste)

> Extract `metra-repo.zip` into the root of this repository and overwrite existing files.
> If `docs/UPDATE_DELETES.txt` exists, delete every path listed in it, then delete that txt file.
> Do not change, reformat or "improve" anything else, and do not touch `.git`, `.github/workflows` secrets or any `.jks` file.
> Commit directly to `main` with the message `Update to vX.Y.Z` and push.

Replace `vX.Y.Z` with the version from `CHANGELOG.md`.

## 3. Check the build
Open **Actions → Build APK**. A green run attaches `Metra-apk` (a signed `Metra.apk`) to the run.
If it is red, open the failed step and send me the last 30 lines of the log.

## 4. Publish the release
**Push `main` first** and wait for a green build; only then create the `v*` tag (for example `v1.0.0`), so the tag points at the right commit.
Two equivalent ways. Both trigger the same build, which attaches `Metra-vX.Y.Z.apk` and fills the notes from `CHANGELOG.md`:

- **GitHub UI:** Releases → *Draft a new release* → *Choose a tag* → type `vX.Y.Z` → *Create new tag* → Publish.
- **Terminal:** `git tag vX.Y.Z && git push origin vX.Y.Z`

Do not upload the APK by hand, the workflow does it. Reusing a version number is not allowed: Android will not update an installed app to the same or a lower version.

The release also carries `Metra-vX.Y.Z.apk.sha256`. Download both and run `sha256sum -c Metra-v1.0.0.apk.sha256`.

## 5. Updating on the phone
The APK must be signed with the **same key** as the installed one.
Add the three secrets once (`ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, see below) and installs will update in place. Without them every build uses a throwaway key and you must uninstall first.
```bash
keytool -genkeypair -keystore metra.jks -alias metra -keyalg RSA -keysize 2048 -validity 10000
base64 -w0 metra.jks   # paste into ANDROID_KEYSTORE_B64
```
Never commit the `.jks`. Back up your `.jks` somewhere safe: if you lose it you can never update the app for existing users.

## Rollback
Re-run the workflow on an older tag, or `git revert` the update commit and publish a **new, higher** version.
