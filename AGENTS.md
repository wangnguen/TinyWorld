# TinyWorld agent guide

Read [Contributing](CONTRIBUTING.md) for branch names, Conventional Commits and PR scope. Use [Development](DEVELOPMENT.md) for setup, commands, IPC and tests. Check [Architecture](ARCHITECTURE.md) before changing process or crate boundaries.

## Working rules

- Finish the change and run the relevant checks before committing. Stage only the intended paths. Keep the PR title conventional and include checks, risks and screenshots for visible changes.
- Use existing area labels where applicable. Add `build` to request both Windows artifacts. Reserve `release` for a release notes issue. The manual Release workflow publishes by default.
- Write public documentation and new comments in English. Translate comments when changing a file's logic. Mechanical moves and formatting can retain existing comments.
- Run `pnpm check`, `pnpm rust:check` and `pnpm rust:test` for changes across both stacks. Verify actual Windows behavior separately.
- Update `packages/core/src/i18n/vi.json` and `en.json` together for user-facing text.
- Keep rendering and Windows calls out of `crates/sim`. Types shared by several crates go in `crates/core`. After changing pond or rod art, run `pnpm render:ponds` and `pnpm prepare:website`. Prices live in `packages/core/src/tackle.json`.

## Desktop UI boundaries

- Entry points in `apps/desktop/src/app/` mount the four windows. Compose features in `windows/`.
- Use `@/features/<name>` from a window. Use relative paths within a feature and keep dependencies between features out of the feature layer.
- Shared UI lives in `components/ui/`, and the text editor of the notes and of answers to tasks in `components/editor/`. Common modules live in `shared/`, including the Tauri transport. Keep domain commands in each feature's API.
- Keep windows still: a change must not move what the user pressed or what stands beside it. Use `SteadyPage`, `Fold` and `SteadyText` from `components/ui/` (`styles/steady.css`), and leave a choice that does not apply in its place, disabled.
- The React Compiler keeps components from drawing again without need. It skips a component with `try`/`finally`, `||=` or `??=` in its functions, so avoid those there.
- Import `styles/tokens.css` once per entry point. Keep styles specific to a window beside that window.

## Pet assets and imports

- `assets/sprite-sources/<source>/` contains exactly four sheets with four columns each
  (`idle-walk-run.png`, `sleep-react-fall.png`, `dragged-land-dizzy.png` and `climb-perch-jump.png`),
  `prompt.txt` and `palette.json`. Do not keep numbered copies such as `-v2`.
- `assets/sprites/<pack>/` contains the generated `pet.json` and WebP images. Edit the source files
  because the generator overwrites the runtime pack.
- `assets/pet-imports/` documents Petdex imports.
  Users now import pets in the app. To bundle a `p-*` pack, `scripts/import-pet.mjs` reads
  `<pack>/import.json` and downloads original artwork to the Git-ignored `.cache/pets/` directory.
- `packages/core/src/petImport.ts` converts Petdex sheets for both the script and the import window
  in `apps/desktop/src/features/pet-import/`, which runs conversion in a Web Worker. If the repository contains
  `p-*` packs, run `node scripts/import-pet.mjs build` after changing the converter and review the diff.
- The app stores user imports under `pets/u-*` in the data directory. See `crates/backend/src/user_pets.rs`.
  The overlay validates each pack before accepting it.

Follow the [sprite review checklist](docs/sprites.md#review-checklist) before downloading or editing artwork. Keep Boggo unchanged unless specifically requested. Never use AI to draw or repair pet frames. Check all twelve states at 1:1 and obtain visual approval.
