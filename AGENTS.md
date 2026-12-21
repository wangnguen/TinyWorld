# TinyWorld agent guide

## Overview

TinyWorld is a Windows desktop pet app written in Rust. The transparent overlay in `crates/overlay/` uses
DirectComposition and Direct2D without WebView2. The behavior simulation lives in `crates/sim/src/`.
Settings and chat use Tauri v2 and React (`apps/desktop/src/`). The overlay starts a separate
`tinyworld.exe --ui` process on demand and communicates with it over a local connection.
See `crates/overlay/src/ipc.rs` and `apps/desktop/src-tauri/src/ui.rs`.

## Development commands

```powershell
pnpm install --frozen-lockfile
pnpm typecheck
pnpm test
pnpm test:sprites
cargo test --locked --workspace --exclude tinyworld
cargo test --locked -p tinyworld
cargo run -p tinyworld-overlay
pnpm dev:desktop
pnpm build:desktop
```

TypeScript and sprite checks require Node.js 22+ and pnpm 11+ with dependencies installed.
For Windows development and builds, use the Rust MSVC toolchain, Visual Studio Build Tools and
WebView2. Run the Tauri shell tests (`-p tinyworld`) separately. Building the shell and overlay
tests together prevents the overlay test executable from starting.

Use `cargo run -p tinyworld-overlay` for a faster overlay-only build. Development builds can run
alongside the installed app and store their data in `%APPDATA%\com.tinyworld.app.dev`. The development
overlay writes the local port and connection token to `ipc.json` there. Scripts use those values
to call commands such as `debug_state` and `debug_pet`.

## Project layout and conventions

### Shared code and translations

- `packages/core/` defines types, the protocol and sprite manifest parsing and validation.
- `packages/core/src/i18n/vi.json` and `packages/core/src/i18n/en.json` contain user-facing text
  for Settings, chat, pet dialogue, tray menus and Rust errors. Update both files together.
  Keep user-facing strings out of the source code.
- `packages/sim/` contains TypeScript shared by Settings and the website for weather,
  lunar dates, calendar events and pet dialogue.

### Windows app

- `crates/sim/src/` contains state machines, physics, movement, terrain, weather, lunar dates,
  dialogue and tests. Keep this code independent of Windows and rendering.
- `crates/overlay/src/` handles DirectComposition, Direct2D, DirectWrite, pointer input, click-through,
  the system tray, multiple monitors and the main loop. Settings and chat commands live in `commands.rs`.
- `crates/overlay/src/pond.rs` and `crates/overlay/src/pond/looks.rs` draw the fishing scene, ponds and rods.
  Prices live in `packages/core/src/tackle.json`. After changing the artwork or adding a style,
  run `pnpm render:ponds` followed by `pnpm prepare:website` to refresh `website/img/fishing/`.
- `crates/backend/` handles settings, persistence, weather, screen time, chat, updates and window
  enumeration in Rust. Verify changes to Windows behavior on Windows.
- `apps/desktop/src-tauri/` builds `tinyworld.exe`, which runs the overlay or opens Settings and chat
  with `--ui`. The React components live in `apps/desktop/src/windows/settings/` and `apps/desktop/src/windows/chat/`.

### Desktop UI boundaries

- Entry points in `apps/desktop/src/app/` mount the four windows. Compose features in `windows/`.
- Use `@/features/<name>` from a window. Use relative paths within a feature and keep dependencies between features out of the feature layer.
- Shared UI lives in `components/ui/`. Common modules live in `shared/`, including the Tauri transport. Keep domain commands in each feature's API.
- Import `styles/tokens.css` once per entry point. Keep styles specific to a window beside that window.

### Pet assets and imports

- `assets/sprite-sources/<source>/` contains exactly four sheets with four columns each
  (`idle-walk-run.png`, `sleep-react-fall.png`, `dragged-land-dizzy.png` and `climb-perch-jump.png`),
  `prompt.txt` and `palette.json`. Do not keep numbered copies such as `-v2`.
- `assets/sprites/<pack>/` contains the generated `pet.json` and WebP images. Edit the source files
  because the generator overwrites the runtime pack.
- `assets/pet-imports/` documents Petdex imports. TinyWorld removed bundled imports on 2026-12-09.
  Users now import pets in the app. To bundle a `p-*` pack, `scripts/import-pet.mjs` reads
  `<pack>/import.json` and downloads original artwork to the Git-ignored `.cache/pets/` directory.
- `packages/core/src/petImport.ts` converts Petdex sheets for both the script and the import window
  in `apps/desktop/src/features/pet-import/`, which runs conversion in a Web Worker. If the repository contains
  `p-*` packs, run `node scripts/import-pet.mjs build` after changing the converter and review the diff.
- The app stores user imports under `pets/u-*` in the data directory. See `crates/backend/src/user_pets.rs`.
  The overlay validates each pack before accepting it.

## Add or edit a character

Import new characters from community sources, currently Petdex. Read the
[import guide](assets/pet-imports/README.md) before running `scripts/import-pet.mjs`.
Follow the repository owner's review process.

1. Before downloading anything, send the owner each candidate's name, description and Petdex link for approval.
2. Use only existing source artwork. Select frames with `pick`, adjust scale with `sizes`, mirror or
   rotate frames and add motion in code. Do not use Codex or imagegen to draw or repair frames.
   Earlier attempts lost eyes, distorted bodies, changed scale and produced incorrect poses.
3. Keep the default character Boggo (`c-boggo`) unchanged unless the owner asks for edits.
4. The owner accepts community fan art, including Pokémon, Chiikawa and memes, for this noncommercial
   hobby project without a separate copyright question. Credit the artist in the
   [import credits table](assets/pet-imports/README.md#credits). The import script updates it during `build`.
5. Send an animation of every state to the owner for visual approval. First check the eyes, consistent
   scale, body proportions, pose and stray pixels around the outline. Tests and `--check` verify
   details such as the baseline and frame boundaries. Visual quality still requires human review.

### Edit Boggo

Boggo uses four pose sheets. See [Create a TinyWorld pet](CREATE_PET.md) and the
[asset guide](assets/README.md). Edit the source sheets, update the `PETS` entry in
`scripts/prepare-sprites.mjs` and run the following commands.

```powershell
node scripts/prepare-sprites.mjs --pet=<source>
pnpm test:sprites
```

The tool separates poses using transparent gaps. Keep poses clear of each other and the image edges.
After regenerating a sheet, count the limbs in every frame. The `--check` command cannot detect
anatomical errors.

Keep the 12 animations in order, starting with `idle`, `walk`, `run`, `sleep`, `react`, `fall`,
`dragged`, `land`, `dizzy`, `climb`, `perch`, `jump`.

## CI and Git

- Before committing sprite or script changes, run at least `pnpm test:sprites`. For broader changes,
  run `pnpm test`, `pnpm typecheck` and both `cargo test` commands above.
- CI checks pull request titles, scans for secrets and selects web and Rust checks by changed paths.
  Pushes to `main` and manual CI runs check both stacks.
- Build produces installer and portable `.exe` artifacts on relevant pushes to `main` and manual runs.
  Add the `build` label to a pull request to test both artifacts before merging.
- Release runs only when manually triggered. It publishes a GitHub release by default.
  Select `draft` to leave the release unpublished.
