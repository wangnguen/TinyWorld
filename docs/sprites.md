# Sprites and pet imports

Choose the [original sheet workflow](#create-a-tinyworld-pet) for new artwork or [import community pets](#import-community-pets) from existing sheets. See [Assets](#assets) for pack fields and fallback behavior.

## Review checklist

1. Submit the candidate's name, description and Petdex link for approval before downloading community artwork. Record the original artist. Keep the default Boggo pack unchanged unless an edit was requested.
2. Use only existing artwork for imports. Do not use AI to draw, repair or fill in frames. Adjust the frame selection, scale or motion in code.
3. Keep the twelve states in order: `idle`, `walk`, `run`, `sleep`, `react`, `fall`, `dragged`, `land`, `dizzy`, `climb`, `perch`, `jump`.
4. Run `pnpm test:sprites`. Compare every frame with the previous version at 1:1. Count limbs, check eyes, colors, outline, scale and alignment. On a 192 px frame, a natural flat edge can extend about 28 px. A continuous opaque edge column of 45 px or more indicates clipping. Inspect the source before accepting it.
5. Review every animation at normal speed and send each state for visual approval. The `--check` tests cannot detect anatomy mistakes.

## Create a TinyWorld pet

> To import a community pet from Petdex, follow the [import guide](#import-community-pets).
> Use the original artwork for imported pets. The four-sheet workflow below describes how Boggo was
> created and how to maintain its artwork or design an original character for TinyWorld.

TinyWorld plays a different WebP animation for each state. The sprite tool converts four pose sheets
into 12 animations.

### 1. Draw four pose sheets

For each sheet, create **one transparent RGBA PNG**. Use four columns of equal square cells, with
one four-frame animation per row. Face the character right in every frame. Keep the entire body inside
each cell and leave a transparent gap between poses. Set background alpha to zero. Leave out text,
grid lines, scenery, shadows and particles.

| File                     | Grid           | Rows from top to bottom           |
| ------------------------ | -------------- | --------------------------------- |
| `idle-walk-run.png`      | 4 × 3 (4:3)    | `idle`, `walk`, `run`             |
| `sleep-react-fall.png`   | 4 × 4 (square) | `ref`, `sleep`, `react`, `fall`   |
| `dragged-land-dizzy.png` | 4 × 4 (square) | `ref`, `dragged`, `land`, `dizzy` |
| `climb-perch-jump.png`   | 4 × 4 (square) | `ref`, `climb`, `perch`, `jump`   |

Start with `idle-walk-run.png`. Use it as the visual reference for the other three sheets so the
linework, colors, accessories and head size stay consistent. Repeat the standing pose in the `ref` row.
The tool uses that row only to measure scale.

Use the archived character descriptions as references for proportions and pose direction. Draw or correct the poses by hand.

- `sleep` — Curl up with eyes closed and breathe slowly.
- `react` — Startle, hop, smile and return to standing.
- `fall` — Spread the limbs in midair.
- `dragged` — Hang vertically from the scruff of the neck with legs dangling.
- `land` — Compress on impact, then gradually stand up.
- `dizzy` — Sit with **spiral eyes in the first frame**. The app shows only that frame and draws the stars.
- `climb` — Face an invisible wall on the right. Keep the body upright, alternate reaching hands and push off with the feet.
- `perch` — Sit on a window edge with legs dangling.
- `jump` — Crouch, take off, hang in the air and prepare to land.

Example character description

```text
Character: Nori, an ORIGINAL tiny chubby green turtle developer mascot.
Design: moss-green shell with three pale mint spots, cream belly, tiny round glasses, a small orange scarf, and a gentle smile.
Anatomy in EVERY cell: FOUR short turtle legs and ONE short tail.
```

### 2. Add the sheets to the project

1. Create `assets/sprite-sources/<name>/`. Use a lowercase name such as `nori`.
2. Save the four sheets under the exact filenames above. Record design notes in `prompt.txt`. Replace
   a sheet in place when regenerating it and avoid numbered copies such as `-v2`.
3. Add an entry to `PETS` in `scripts/prepare-sprites.mjs`.

   ```js
   { source: "nori", folder: "c-nori", mouthY: 115, name: "Nori — Turtle", height: 135 },
   ```

   - `source` names the directory under `assets/sprite-sources/`.
   - `folder` names the output directory under `assets/sprites/`. Use the `c-` prefix for original characters.
   - `name` appears in Settings.
   - `height` sets the standing height in a 192 px frame. Typical values range from 100 to 155.
   - `mouthY` sets the pixel row the chat bubble points to.

   Leave out `reuse`, `recolor` and `fill` unless you need [small frame corrections](../assets/sprite-sources/README.md#edit-a-pose).

4. Generate and validate the pack from the repository root.

   ```powershell
   node scripts/prepare-sprites.mjs --pet=nori
   pnpm test:sprites
   ```

The script writes `assets/sprites/c-nori/pet.json` and 12 WebP strips, each with four frames side by side.
Edit the source sheets because the next run overwrites generated files in `assets/sprites/`.

### 3. Review before pushing

Open [the sprite viewer](../assets/sprite-sources/index.html) in a browser and inspect every frame.

- Count the limbs. Legs should keep their length during a run. A side view should show one eye.
- Check that `walk` and `run` show four distinct alternating leg positions.
- In `dragged`, check the limb attachments and make sure the legs hang down.
- In `climb`, check that the pet reaches toward the wall on the right.
- Look for clipping, opaque backgrounds and changes in color, accessories or size between states.

Run `pnpm test` before pushing. Add the `build` label to the pull request for Windows executables.

## Assets

Edit the source artwork here and regenerate the icons or sprite packs. Direct edits to generated
files disappear on the next run.

| Path                       | Purpose                                                                                                                                 |
| -------------------------- | --------------------------------------------------------------------------------------------------------------------------------------- |
| `icon.png`                 | Transparent TinyWorld logo for the app, tray, installer and portable executable. A cream-colored pet holds a blue planet with a sprout. |
| `branding/logo-prompt.txt` | Original design brief for the logo                                                                                                      |
| `sprites/<pack>/`          | Runtime pack with `pet.json` and WebP images                                                                                            |
| `sprite-sources/`          | Four pose sheets per character, prompts and an [animation viewer](../assets/sprite-sources/README.md)                                   |
| `pet-imports/`             | [Instructions for bundling Petdex pets](#import-community-pets). No imported pets currently ship with the app.                          |

### Sprite packs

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

[Imported Petdex packs](#import-community-pets) use `p-*` for scripted imports and `u-*` for
in-app imports. They share the same frame size and baseline but use smooth edges (`pixelArt: false`)
with partial transparency. Each animation uses one to eight frames. All 12 animations share one
`atlas.webp` encoded at quality 92 with lossless alpha. The manifest uses `row` to locate each strip.
Animations such as `walk` and `run` can share a row.

### Add a character

- **Import a pet.** Users can import pets in the app. To bundle an existing Petdex pet or a compatible
  folder, run [the import tool](#import-community-pets). Use only the original artwork.
- **Draw four sheets.** Follow the [source sheet guide](../assets/sprite-sources/README.md). Save four-column sheets
  in `sprite-sources/<name>/`, add the pet to `PETS` in `scripts/prepare-sprites.mjs` and run the script.
- **Build a pack by hand.** Place PNG or WebP images and `pet.json` in `sprites/<pack>/`.
  The generator's `--check` skips these packs. Add a dark outline to light characters so they remain
  visible on light backgrounds. The renderer draws the artwork as supplied.

Vite bundles packs at build time. Restart `pnpm dev:desktop` after adding or changing a pack.

### `pet.json`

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

#### Manifest fields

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

#### Animation fields

| Field    | Required | Default          | Description                                                 |
| -------- | -------- | ---------------- | ----------------------------------------------------------- |
| `image`  | Yes      |                  | Case-insensitive PNG or WebP path relative to `pet.json`    |
| `fps`    | Yes      |                  | Playback speed from 0.5 to 60 frames per second             |
| `frames` |          | Remaining frames | Frame count from `start` to the end of the image if omitted |
| `start`  |          | `0`              | First frame, counting left to right and then down           |
| `row`    |          | `0`              | Starting row in a shared sheet                              |
| `loop`   |          | `true`           | Set to `false` to play once and hold the last frame         |

#### States and fallbacks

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

### Replace the logo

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

## Import community pets

Community pets currently come from [Petdex](https://petdex.dev). They use an existing sprite sheet
instead of the [four original pose sheets](../assets/sprite-sources/README.md). Users import pets in the app. This guide also covers
bundling a pet with [the import script](../scripts/import-pet.mjs), which produces
`../sprites/<pack>/pet.json` and `atlas.webp`.

**Use only the source artwork. Do not generate extra poses with AI.** Petdex sheets lack dedicated
climbing, sleeping, dizzy, falling and carried poses. Pick the closest original frames, such as closed
eyes for sleep or raised hands for climbing. The converter can mirror, resize, swing, tilt and animate
breathing.

The script and **Settings → Pets → Import pet** share [the conversion logic](../packages/core/src/petImport.ts).
In the app, open a Petdex link, a downloaded Petdex ZIP or a pet folder and select frames in the preview.
The app saves `pet.json`, `atlas.webp`, the original image and `import.json` under `pets/u-<name>/` in
the app data directory. Local sources can use `"type": "file"`. These files stay outside the repository.

The script resizes with sharp. The app uses its own Lanczos3 implementation (`resample`), so the
images can differ at the byte level. When the repository contains `p-*` packs, run
`node scripts/import-pet.mjs build` after editing `petImport.ts`. Review the diff and confirm every
change is intentional.

### Import directory

Each `<pack>/` directory here contains only `import.json`.

| Field     | Description                                                                                                                                               |
| --------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `name`    | Display name in Settings                                                                                                                                  |
| `facing`  | Direction in the walking frames, `"right"` by default or `"left"`. The converter records it in `pet.json` so the overlay can mirror the original artwork. |
| `height`  | Standing height in a 192 px frame. The default of 132 displays at about 66 px at 100% size.                                                               |
| `source`  | Source page, artist, image URL and SHA-256. The build downloads originals to the ignored `.cache/pets/<pack>/` directory and rejects a changed hash.      |
| `measure` | Row used to measure height when `idle` lacks a standing pose, e.g. `"waving"` for Snorlax                                                                 |
| `sizes`   | Scale corrections for individual rows or frames                                                                                                           |
| `pick`    | Frame selection for each state                                                                                                                            |

### Conversion

Petdex uses a sprite sheet with eight columns of 192 × 208 cells. The rows are `idle`,
`running-right`, `running-left`, `waving`, `jumping`, `failed`, `waiting`, `running` and `review`.
The converter ignores two additional rows in v2. It cleans each frame, scales it to `height` and
places the feet at y = 179. Centering the frames of a state as a group preserves relative movement.

| State           | Default                                                         | When to override                                                                                                                                                                                    |
| --------------- | --------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `idle`, `perch` | `idle`                                                          | Choose a standing or seated pose if the source uses `idle` for sleep.                                                                                                                               |
| `walk`, `run`   | `running-right`, faster for `run`                               | Check the direction in the walking preview.                                                                                                                                                         |
| `react`         | `waving`                                                        |                                                                                                                                                                                                     |
| `jump`          | Four `jumping` poses for crouch, flight, touchdown and recovery | If that row looks inconsistent, as with Aurelion Sol, choose exactly four frames in that order from other rows. Omit `motion`. The flight frame stays visible throughout the leap to a window edge. |
| `land`          | `jumping` from touchdown to standing                            | Select the landing sequence. With more than four frames, playback speeds up to finish in 0.25 seconds.                                                                                              |
| `sleep`         | `waiting`                                                       | Choose one closed-eye frame from `waiting`, `idle`, `review` or a reclining `failed` pose and add `"motion": "breathe"`.                                                                            |
| `dizzy`         | First `failed` frame                                            | Pick spiral eyes or a dazed expression. The app adds swaying and stars.                                                                                                                             |
| `climb`         | `waving`                                                        | Pick two frames reaching toward the wall, on the right unless `facing` is `left`. For symmetrical pets, append mirrored copies to alternate hands.                                                  |
| `fall`          | Airborne `jumping` frame with `"motion": "tilt"`                | Try several `jumping` frames with arms spread and `tilt`.                                                                                                                                           |
| `dragged`       | Airborne `jumping` frame with `"motion": "swing"`               | Use one frame with raised or outstretched arms and `swing`.                                                                                                                                         |

#### `pick`

```json
"pick": {
  "sleep": { "row": "waiting", "frames": [1], "motion": "breathe" },
  "climb": { "frames": ["waving:2", "waving:1", "waving:2:flip", "waving:1:flip"] },
  "walk": { "frames": ["running-left:0:flip", "running-left:1:flip"] },
  "idle": { "row": "waiting" }
}
```

- `row` selects a source row. On its own it uses the entire row.
- `frames` accepts indices in `row` or `"row:index"` strings. Append `:flip` to mirror a frame
  horizontally, for example to raise the other hand or reuse left-facing artwork.
- `motion` cycles through the chosen frames while applying a movement.
  - `swing` pivots around the top of the head as if held by the scruff (8 frames).
  - `tilt` rocks around the center of the body (8 frames).
  - `breathe` slowly lowers and widens the body with the feet planted (6 frames).
  - `false` disables the default movement.
- `angle` rotates the entire sequence around the feet by a fixed number of degrees. Positive values turn clockwise.
- `flip` mirrors the entire state when `true` and preserves the source orientation when `false`.
  Omit it for automatic detection.

#### Match the walking direction

The app mirrors the whole pack as the pet changes direction. If other rows face away from the walking
pose, the pet turns around whenever it stops. For example, Boba and Momonga have their tails on
the right in every row except the running rows.

For each state except `walk` and `climb`, the converter reduces the artwork within its bounding box
to a color grid. It compares the original and mirrored grids with the walking frames. If the mirrored
version scores more than 0.10 higher, it flips the entire state together. Front-facing pets usually
score near zero and keep their original orientation. Check the states listed by `build` and override
incorrect choices with `flip` in `pick`.

Climbing depends on where the hands reach. Momonga, for example, reaches toward its tail.
Use the wall marker in the **Climb** preview to check contact at the overlay's actual wall position.

#### `sizes`

Some rows change scale. Duo's `jumping` row is 14% smaller to fit raised wings, while Usagi's
`idle` row is 15% larger. Set one multiplier per row or supply an array of per-frame multipliers.

```json
"sizes": { "jumping": 1.16, "waving": [1, 1.09, 1.14, 1.1] }
```

The build estimates unusual sizes from body area. Outstretched arms and reclining poses can skew
the estimate. Compare stable features such as eye spacing, head width, a patch of hair or a hat.

#### Clean up source frames

Incomplete background removal can leave gray specks along the outline or under the feet, shifting
the baseline. Snorlax is one example. In each 192 × 208 cell the script removes detached regions
with fewer than 16 solid pixels and isolated nearly transparent pixels. In the original batch,
intentional details such as sleep bubbles, sparkles, tremor marks and a falling apple had at least
37 solid pixels and survived cleanup.

### Commands

```powershell
node scripts/import-pet.mjs add petdex:boba          # Download, write import.json and build p-boba
node scripts/import-pet.mjs add folder:./example --id=p-example --author="Artist"  # Read pet.json and its sheet
node scripts/import-pet.mjs build                    # Rebuild all imports after editing import.json
node scripts/import-pet.mjs build p-boba p-duo       # Rebuild selected packs
node scripts/import-pet.mjs --check                  # Validate as part of pnpm test:sprites
```

The build also updates the [import credits](../assets/pet-imports/README.md#credits) and the [sprite viewer](../assets/sprite-sources/index.html) data.

### Add a bundled pet

1. Send the repository owner each candidate's name, description and Petdex link for approval before downloading.
2. Run `node scripts/import-pet.mjs add petdex:<slug> --id=p-<name> --name="Name — Species"`.
3. Inspect every row of `.cache/pets/<pack>/source.*` alongside the Petdex `pet.json`. Set `pick`
   for `sleep`, `dizzy`, `climb`, `fall` and `dragged`. Adjust `idle` and `walk` if the poses or
   scale differ from the row labels. The build lists states still using defaults.
4. Compare head and eye sizes across states and adjust `sizes` where necessary.
5. Run `build` and check each animation in [the viewer](../assets/sprite-sources/index.html).
   Look for missing eyes, size changes, inappropriate poses and stray pixels.
6. Add the character's persona to both `packages/core/src/i18n/vi.json` and `packages/core/src/i18n/en.json`.
7. Run `pnpm test:sprites`.

#### Problems found in the first batch

- **Walking backward.** Both running rows of Aurelion Sol (`aurelion-sol-2`) face left.
  Set `"facing": "left"` and watch the pet walk both ways in the import preview.
- **Misleading row names.** Snorlax sleeps in `idle`. Use `waiting` for `idle` and `perch`, and `idle` for `sleep`.
- **Different scales.** Check Duo, Hachiware, Boba, Usagi and Snorlax. Pikachu's `running-right`
  is only 0.71 times normal size, so mirror `running-left` instead.
- **Asymmetry.** Mirroring individual frames makes tails, cups and apples jump between sides.
- **Unsuitable poses.** The `failed` row often shows crying or collapsing. Usagi wears a different
  costume in that row, making it unsuitable.

### Credits

See the [generated artist credits](../assets/pet-imports/README.md#credits).
