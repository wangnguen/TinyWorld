# Assets

Edit the source artwork here and regenerate the icons or sprite packs. Direct edits to generated
files disappear on the next run.

| Path                       | Purpose                                                                                                                                 |
| -------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| `icon.png`                 | Transparent TinyWorld logo for the app, tray, installer and portable executable. A cream-colored pet holds a blue planet with a sprout. |
| `branding/logo-prompt.txt` | Original imagegen prompt for the logo                                                                                                   |
| `sprites/<pack>/`          | Runtime pack with `pet.json` and WebP images                                                                                            |
| `sprite-sources/`          | Four pose sheets per character, prompts and an [animation viewer](sprite-sources/README.md)                                             |
| `pet-imports/`             | [Instructions for bundling Petdex pets](pet-imports/README.md). No imported pets currently ship with the app.                           |

## Sprite packs

Each directory in `sprites/` contains a `pet.json` manifest. Choose a pet from the tray under
**Settings… → Pets**. The app stores the directory name in `settings.json`.

If no pack is selected or the selection is missing, the app looks for **Boggo** (`c-boggo`).
Both `crates/overlay/src/sprites.rs` and `apps/desktop/src/shared/sprites/sprites.ts` define `DEFAULT_PACK`.
If Boggo is missing, the app picks the first available pack in directory name order.
Invalid manifests stay out of the list. If no pack is available or loading fails, the app draws
a temporary 16 × 16 blob and logs the reason to the console. In development, choose **Open DevTools** from the tray.

```
assets/sprites/c-boggo/
├── pet.json
├── idle.webp
├── walk.webp
└── ...              # 12 animations including climb, perch and jump, each a four-frame strip
```

The sprite tool generates Boggo from `sprite-sources/`. Each animation has four right-facing
192 × 192 frames with a dark outline, binary alpha (0 or 255) and feet at y = 179.
With `scale: 0.5`, each frame occupies 96 × 96 CSS pixels at 100% size. At 200%, one image pixel
maps to one CSS pixel.

[Imported Petdex packs](pet-imports/README.md) use `p-*` for scripted imports and `u-*` for
in-app imports. They share the same frame size and baseline but use smooth edges (`pixelArt: false`)
with partial transparency. Each animation uses one to eight frames. All 12 animations share one
`atlas.webp` encoded at quality 92 with lossless alpha. The manifest uses `row` to locate each strip.
Animations such as `walk` and `run` can share a row.

## Add a character

- **Import a pet.** Users can import pets in the app. To bundle an existing Petdex pet or a compatible
  folder, run [the import tool](pet-imports/README.md). Use only the original artwork.
- **Draw four sheets.** Follow the [source sheet guide](sprite-sources/README.md). Save four-column sheets
  in `sprite-sources/<name>/`, add the pet to `PETS` in `scripts/prepare-sprites.mjs` and run the script.
- **Build a pack by hand.** Place PNG or WebP images and `pet.json` in `sprites/<pack>/`.
  The generator's `--check` skips these packs. Add a dark outline to light characters so they remain
  visible on light backgrounds. The renderer draws the artwork as supplied.

Vite bundles packs at build time. Restart `pnpm dev:desktop` after adding or changing a pack.

## `pet.json`

This abbreviated Boggo example uses one horizontal WebP strip per animation.

```json
{
  "name": "Boggo — Coder Frog",
  "frameWidth": 192,
  "frameHeight": 192,
  "scale": 0.5,
  "anchor": { "x": 96, "y": 180 },
  "animations": {
    "idle": { "image": "idle.webp", "frames": 4, "fps": 5 },
    "walk": { "image": "walk.webp", "frames": 4, "fps": 8 },
    "react": { "image": "react.webp", "frames": 4, "fps": 8, "loop": false },
    "dizzy": { "image": "dizzy.webp", "frames": 1, "fps": 1 }
  }
}
```

For a shared atlas, specify the starting `row`.

```json
"walk": { "image": "atlas.webp", "row": 1, "frames": 4, "fps": 8 }
```

### Manifest fields

| Field                       | Required | Default       | Description                                                                                                                                                |
| --------------------------- | -------- | ------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `frameWidth`, `frameHeight` | Yes      |               | Frame dimensions in source pixels                                                                                                                          |
| `name`                      |          | `"pet"`       | Display name                                                                                                                                               |
| `scale`                     |          | `2`           | Drawing scale at 100% size. A 192 × 192 frame at 0.5 occupies 96 × 96 CSS pixels.                                                                          |
| `pixelArt`                  |          | `true`        | Preserve hard pixel edges when scaling. Use `false` for smooth artwork.                                                                                    |
| `facing`                    |          | `"right"`     | Direction in the artwork. The app mirrors the sprite when moving the other way.                                                                            |
| `anchor`                    |          | Bottom center | Foot position. Reduce `y` if transparent space below the feet makes the pet float.                                                                         |
| `mouthY`                    |          | Estimated     | Mouth row in the first `idle` frame. Cold breath starts at the face edge on this row. The estimated frontmost point may land on a hand, hat or headphones. |
| `animations`                | Yes      |               | Maps engine states to animation images                                                                                                                     |

### Animation fields

| Field    | Required | Default          | Description                                                 |
| -------- | -------- | ---------------- | ----------------------------------------------------------- |
| `image`  | Yes      |                  | Case-insensitive PNG or WebP path relative to `pet.json`    |
| `fps`    | Yes      |                  | Playback speed from 0.5 to 60 frames per second             |
| `frames` |          | Remaining frames | Frame count from `start` to the end of the image if omitted |
| `start`  |          | `0`              | First frame, counting left to right and then down           |
| `row`    |          | `0`              | Starting row in a shared sheet                              |
| `loop`   |          | `true`           | Set to `false` to play once and hold the last frame         |

### States and fallbacks

Only `idle` is required. The other states are `walk`, `run`, `sleep`, `dragged` (held),
`fall`, `land`, `react` (clicked), `dizzy` (after a long fall), `climb`, `perch` (on a window edge)
and `jump` (between windows).

| Missing state       | Fallback                     |
| ------------------- | ---------------------------- |
| `walk` or `run`     | The other state, then `idle` |
| `dragged` or `fall` | The other state, then `idle` |
| `climb`             | `dragged`, then `idle`       |
| `jump`              | `react`                      |
| `sleep` or `dizzy`  | Hold the first `idle` frame  |
| Other states        | `idle`                       |

For `climb`, face the wall and extend the hands to the front edge of the frame. The app measures
the distance from the foot anchor to the foremost pixel to place the hands against the window.
For `jump`, supply exactly four frames showing preparation, flight, touchdown and recovery.
The jump phase determines the frame, so the app ignores `fps`.

The app adds swaying and orbiting stars during `dizzy`. A single dazed expression is enough.
Use flat colors because alternating shades look noisy as the frame sways for 2.5 seconds.
Draw the entire sleeping pose, including closed eyes and a curled body, in `sleep`.

## Replace the logo

1. Replace `assets/icon.png` with a transparent square PNG at least 1024 × 1024 pixels.
2. From the repository root, run the following in PowerShell.

   ```powershell
   pnpm icons:desktop
   ```

   The Tauri CLI updates `icon.ico` and the PNGs in `apps/desktop/src-tauri/icons/`.
   Icons for macOS, Microsoft Store, Android and iOS stay in `target/`. TinyWorld supports Windows only.

   [The small icon script](../scripts/small-icons.mjs) redraws the **16, 24 and 32 px** versions on
   a pixel grid and rebuilds `icon.ico`. Shrinking the full logo blurs the eyes and mouth at tray and
   title bar sizes. If the design changes, update the drawings in that script and preview them with
   `node scripts/small-icons.mjs --preview preview.png`.

3. Run `pnpm build:desktop`. The installer and uninstaller use `icons/icon.ico`. The executable and tray
   use icons from the same source. The Build and Release workflows regenerate icons before building.
   During development, editing `icon.ico` alone leaves the old icon embedded in the executable.
   Touch `apps/desktop/src-tauri/build.rs` to rerun the build script, or run `cargo clean` and restart `pnpm dev:desktop`.
