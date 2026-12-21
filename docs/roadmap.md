# Roadmap

Track individual proposals and bugs in [GitHub Issues](https://github.com/wangnguen/TinyWorld/issues).

## Available

| Area         | What works today                                                           |
| ------------ | -------------------------------------------------------------------------- |
| Desktop pets | Up to three pets, dragging, throwing, climbing, perching and tray controls |
| World        | Local weather, day and night, solar and lunar events, dialogue             |
| Fishing      | Collections, pond weather, mutations, basket, shop and previews            |
| Health       | Optional screen time, break, water and bedtime reminders                   |
| Assistant    | Chat, task shortcuts, reminders and screenshots                            |
| Notes        | Editing, images, pinned notes and Markdown export                          |
| Characters   | Bundled characters, Petdex and local imports, animation editor             |
| Music        | Desktop music corner and visual effects                                    |
| Distribution | Windows setup, portable build and update checks                            |

## In progress

- Verify fullscreen hiding and restoration on a physical two-monitor setup. Check both monitors and switch the active fullscreen window between them.

The fish variant colors and pond weather illustrations have passed visual review.

## Next

1. Extract shared settings, geometry, window, media, preview and localization types into `tinyworld-core`. Remove the simulation's dependency on the backend and test it on Ubuntu.
2. Split `crates/overlay/src/app.rs` into smaller modules.
3. Evaluate separate assistant and Win32 crates where the boundaries are clear.
4. Document the safety invariants of unsafe blocks, then enforce `clippy::undocumented_unsafe_blocks`.
5. Upgrade Vite and Vitest to major versions 8 and 5 respectively.
6. Revisit Dependabot, Tailwind and shadcn if needed.

## Out of scope

- Browser extensions, Spotify integration and opening extra tabs for the music corner.
- Display scaling other than 100%.
