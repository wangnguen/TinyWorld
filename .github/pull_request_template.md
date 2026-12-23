## Summary

<!-- What this PR adds or changes, one bullet per point. Say the default (on/off) and where to find it. -->

-

## Why

<!-- The problem a user hits, in a short paragraph. Link the issue (Closes #N), or say why there is none. -->

## Changes

<!-- One bullet per area. Delete the areas you didn't touch. -->

- **Overlay (`crates/overlay`)**:
- **Shared types (`crates/core`)**:
- **Simulation (`crates/sim`)**:
- **Backend (`crates/backend`)**:
- **Assistant (`crates/assistant`)**:
- **Desktop UI (`apps/desktop/src`)**:
- **Text (`vi.json`, `en.json`)**:
- **Sprites / assets**:
- **Website / docs / CI**:

## Testing

<!-- Delete the blocks that don't apply. -->

### Rust

- `cargo fmt --all --check`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `cargo test --locked --workspace --exclude tinyworld`
- `cargo test --locked -p tinyworld`

### Desktop UI and packages

- `pnpm format:check`
- `pnpm lint`
- `pnpm typecheck`
- `pnpm test`

### Sprites

- `pnpm test:sprites`
- Checked every changed animation by eye at 1:1

### By hand

- Ran the app and verified:
- Windows: <10 or 11, build>, monitors: <n>, scale: 100%

## Screenshots / Recordings (if UI changed)

<!-- At 1:1. A GIF for animations. -->

### Before

### After

## Risks / Notes

-

## Checklist

- [ ] A new feature or a large change was discussed in an issue first
- [ ] PR title follows Conventional Commits and says what users get, not which files changed
- [ ] New user-facing text is in both `vi.json` and `en.json`
- [ ] Docs updated for user-visible changes (`README.md`, `docs/`)
- [ ] No secrets, API keys or build output
