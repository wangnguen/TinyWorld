# Builds and releases

TinyWorld uses SemVer on the **0.x** line during early development. Increment the minor version for features or incompatible changes and the patch version for fixes. Choose a numeric version higher than the latest release tag. A published version must never be reused.

## Building a release

```bash
pnpm icons:desktop   # regenerate the icons if you just replaced assets/icon.png
pnpm build:desktop   # NSIS installer in target/release/bundle/nsis
```

The source logo is [`assets/icon.png`](../assets/icon.png), shared by the app, the system tray, the installer
and the portable exe (how to replace it: [logo guide](sprites.md#replace-the-logo)). The Build and
Release workflows on GitHub generate the icon set from this logo before compiling.

### Continuous integration and Windows builds

[CI](../.github/workflows/ci.yml) checks pull request titles, scans for secrets and selects frontend,
Rust and dependency checks based on changed paths. Pushes to `main` and manual CI runs check both stacks.

[Build](../.github/workflows/build.yml) runs on relevant pushes to `main`, pull requests carrying the
`build` label and manual requests. It runs tests before producing two Windows executables.
These downloads are for testing and do not create a GitHub Release.

To download: GitHub → **Actions** tab → click the latest run → **Artifacts** at the bottom of the page. Each
file is its own artifact and downloads as the `.exe` itself, not a zip (kept for 30 days).

| File                                                         | Use it to                                                                                 |
| ------------------------------------------------------------ | ----------------------------------------------------------------------------------------- |
| `TinyWorld_<version>-<run number>-<commit>_x64-setup.exe`    | Install the app (with shortcuts, uninstallable from Settings)                             |
| `TinyWorld_<version>-<run number>-<commit>_x64-portable.exe` | Run it directly without installing (needs WebView2, preinstalled on recent Windows 10/11) |

`<version>` is the upcoming version: if the commit has already been released, that exact version;
otherwise the latest release with its last number bumped (`1.3.3` if `v1.3.2` exists). This version is
also baked into the app; the Settings window shows it with the run number and commit (e.g.
`Version 1.3.3 · build 57 · 14e831c`) to tell it apart from the Release of the same version. In dev it
shows `Dev build`.

If the tests fail, no files are built. Pushing repeatedly cancels the older build and keeps only the
newest. It only builds when a push changes something that goes into the app: `apps/desktop/`, `crates/`, `packages/`,
`assets/` (sprites, icons), `scripts/`, dependencies. A push that only touches `.md` files or the landing
page (`website/`) doesn't build. To rebuild without pushing: **Actions → Build → Run workflow**.

### Releasing with GitHub Actions (manual)

To publish an official release on the **Releases** page, the
[`.github/workflows/release.yml`](../.github/workflows/release.yml) workflow runs the tests, builds
`TinyWorld_<version>_x64-setup.exe` and `TinyWorld_<version>_x64-portable.exe`, and attaches both to the
GitHub Release `v<version>`.

1. Open an issue titled `Release v<version>` with the `release` label. Write the release notes in its body.
2. In **Actions > Release > Run workflow**, enter the numeric version (for example, `0.2.0`),
   the required `notes_issue` number and an optional `theme`. The version must exceed the latest numeric release tag.
3. **Publishing is the default (`draft: false`).** Select **draft** to review the files first. A rerun can replace
   the assets of an unpublished draft. Select **prerelease** to mark a preview release.

The workflow runs CI, attaches both executables and `SHA256SUMS.txt`, and combines the issue text
(without HTML comments) with GitHub's generated notes. When the workflow publishes the release,
it posts the link on the notes issue and closes it. A draft leaves the issue open.

### In-app updates

The app ([`update.rs`](../crates/backend/src/update.rs)) asks GitHub for the repo's `releases/latest` 20
seconds after starting and then every 6 hours; the **Check for updates** button under the version line in
Settings asks right away. If there's a newer version (compared by `x.y.z`) with a `*-setup.exe` file,
Settings shows a **Version x.y.z is available** card and one pet says a line (once per version). Clicking
**Update now** downloads the installer to `%TEMP%\TinyWorld-update`, checks its size and its SHA-256 against
the `digest` GitHub lists for the file (catches a damaged or swapped download; it's no substitute for code
signing; assets uploaded before GitHub had digests are only size-checked), quits
the app as if you clicked Quit, then runs the installer with `/P /UPDATE /R` (progress only, installs over
the existing install folder, then reopens the app). A portable copy that updates becomes an installed
copy; the NSIS hook closes the running copy and points "Start with Windows" at the newly installed one.

- Only **published** releases are offered: drafts and pre-releases aren't in `releases/latest`.
- Double-clicking an installer newer than the installed version goes through the same flow: the hook in
  [`hooks.nsh`](../apps/desktop/src-tauri/windows/hooks.nsh) reruns the installer with `/P /UPDATE /R`, skipping
  the "Already Installed" page (that page preselects uninstalling the old version first, and some machines
  report "Unable to uninstall!").
- Builds from `main` and labeled pull requests have a version ≥ the latest release, so they're never offered an "update" back
  to an older version.
- Dev runs don't check on their own (set `TINYWORLD_CHECK_UPDATE` to enable it) and don't install
  updates, because the installer would overwrite the real installed copy on the machine (set
  `TINYWORLD_INSTALL_UPDATE` to try the whole flow).
- To test checking and downloading against the real GitHub: `cargo test -p tinyworld-backend -- --ignored
github_that`.

Use the exact setup and portable names above. Verify that GitHub reports a SHA-256 digest for the setup asset and that both downloads match `SHA256SUMS.txt`. A 2.x installation requires a manual setup download to move to 0.x.

## Writing release notes

Explain what changed for users, what was fixed and where to find each feature.

1. Start when the maintainer requests a release for `x.y.z`.
2. Compare the previous tag with `main` at `GET /repos/wangnguen/TinyWorld/compare/<previous-tag>...main`. Read the summary, rationale and screenshots of every merged PR in that range. For the first release, review the merged history.
3. Create a `Release vx.y.z` issue with the `release` label. Draft its body using the template below. Reattach the relevant PR screenshots and GIFs to the issue.
4. The maintainer reviews and edits the issue directly.
5. The maintainer runs Release with `version`, `notes_issue` and optionally `theme`. Publication appends generated notes and closes the issue.

Write in English for users. Describe the result, for example “Pets can now fish after dark.” Include the control location and default, for example “Turn it on in **Settings > Fishing**. On by default.”

- Give each major feature a level-two heading about what users can do. Include an image or GIF for a visible change.
- Group small features and improvements under **Smaller things**.
- Group bugs under **Fixes**. Describe the symptom that went away, for example “Pets no longer appear over fullscreen video on the second monitor.”
- Thank external contributors on the relevant line with `Thanks @handle!` using their real GitHub handle.
- Leave internal refactors, CI and documentation to the generated **What's Changed** section.
- For a release without major features, keep only the applicable **Smaller things** and **Fixes** sections.

```markdown
<!-- Summarize the release in one or two sentences. -->

## <What users can now do>

<Describe the effect, where to enable it and the default.> Thanks @handle!

<GIF or screenshot>

## Smaller things

- **<Short label>** improves <user-visible result>.

## Fixes

- <The problem users saw> no longer happens.
```

GitHub appends **What's Changed**, **New Contributors** when applicable, and a **Full Changelog** comparison link.

## Before publishing

- Confirm the target commit, version, issue title, label, reviewed text and attachments.
- Check CI and the Windows Build artifacts. Test both the portable executable and setup on Windows.
- Verify upgrades, data retention, startup registration and uninstall in an isolated profile. For the 2.x transition, test installing over an existing copy with settings and imported pets.
- Check the draft and prerelease inputs deliberately. Confirm the asset names, sizes and digests before offering the update.
