# Import community pets

Community pets currently come from [Petdex](https://petdex.dev). They use an existing sprite sheet
instead of the [four original pose sheets](../sprite-sources/README.md). On 2026-12-09, TinyWorld
removed the eight bundled `p-*` packs. Users now import pets in the app. This guide also covers
bundling a pet with [the import script](../../scripts/import-pet.mjs), which produces
`../sprites/<pack>/pet.json` and `atlas.webp`.

**Use only the source artwork. Do not generate extra poses with AI.** Petdex sheets lack dedicated
climbing, sleeping, dizzy, falling and carried poses. Pick the closest original frames, such as closed
eyes for sleep or raised hands for climbing. The converter can mirror, resize, swing, tilt and animate
breathing. Earlier attempts to generate missing poses with Codex lost eyes, distorted bodies and
changed the pet's size.

The script and **Settings → Pets → Import pet** share [the conversion logic](../../packages/core/src/petImport.ts).
In the app, open a Petdex link, a downloaded Petdex ZIP or a pet folder and select frames in the preview.
The app saves `pet.json`, `atlas.webp`, the original image and `import.json` under `pets/u-<name>/` in
the app data directory. Local sources can use `"type": "file"`. These files stay outside the repository.

The script resizes with sharp. The app uses its own Lanczos3 implementation (`resample`), so the
images can differ at the byte level. When the repository contains `p-*` packs, run
`node scripts/import-pet.mjs build` after editing `petImport.ts`. Review the diff and confirm every
change is intentional.

## Import directory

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

## Conversion

Petdex uses the Codex pet format with eight columns of 192 × 208 cells. The rows are `idle`,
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

### `pick`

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

### Match the walking direction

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

### `sizes`

Some rows change scale. Duo's `jumping` row is 14% smaller to fit raised wings, while Usagi's
`idle` row is 15% larger. Set one multiplier per row or supply an array of per-frame multipliers.

```json
"sizes": { "jumping": 1.16, "waving": [1, 1.09, 1.14, 1.1] }
```

The build estimates unusual sizes from body area. Outstretched arms and reclining poses can skew
the estimate. Compare stable features such as eye spacing, head width, a patch of hair or a hat.

### Clean up source frames

Incomplete background removal can leave gray specks along the outline or under the feet, shifting
the baseline. Snorlax is one example. In each 192 × 208 cell the script removes detached regions
with fewer than 16 solid pixels and isolated nearly transparent pixels. In the original batch,
intentional details such as sleep bubbles, sparkles, tremor marks and a falling apple had at least
37 solid pixels and survived cleanup.

## Commands

```powershell
node scripts/import-pet.mjs add petdex:boba          # Download, write import.json and build p-boba
node scripts/import-pet.mjs add folder:./example --id=p-example --author="Artist"  # Read pet.json and its sheet
node scripts/import-pet.mjs build                    # Rebuild all imports after editing import.json
node scripts/import-pet.mjs build p-boba p-duo       # Rebuild selected packs
node scripts/import-pet.mjs --check                  # Validate as part of pnpm test:sprites
```

The build also updates the credits below and the [sprite viewer](../sprite-sources/index.html) data.

## Add a bundled pet

1. Send the repository owner each candidate's name, description and Petdex link for approval before downloading.
2. Run `node scripts/import-pet.mjs add petdex:<slug> --id=p-<name> --name="Name — Species"`.
3. Inspect every row of `.cache/pets/<pack>/source.*` alongside the Petdex `pet.json`. Set `pick`
   for `sleep`, `dizzy`, `climb`, `fall` and `dragged`. Adjust `idle` and `walk` if the poses or
   scale differ from the row labels. The build lists states still using defaults.
4. Compare head and eye sizes across states and adjust `sizes` where necessary.
5. Run `build` and check each animation in [the viewer](../sprite-sources/index.html).
   Look for missing eyes, size changes, inappropriate poses and stray pixels.
6. Add the character's persona to both `packages/core/src/i18n/vi.json` and `packages/core/src/i18n/en.json`.
7. Run `pnpm test:sprites`.

### Problems found in the first batch

- **Walking backward.** Both running rows of Aurelion Sol (`aurelion-sol-2`) face left.
  Set `"facing": "left"` and watch the pet walk both ways in the import preview.
- **Misleading row names.** Snorlax sleeps in `idle`. Use `waiting` for `idle` and `perch`, and `idle` for `sleep`.
- **Different scales.** Check Duo, Hachiware, Boba, Usagi and Snorlax. Pikachu's `running-right`
  is only 0.71 times normal size, so mirror `running-left` instead.
- **Asymmetry.** Mirroring individual frames makes tails, cups and apples jump between sides.
- **Unsuitable poses.** The `failed` row often shows crying or collapsing. Usagi wears a different
  costume in that row, making it unsuitable.

## Credits

<!-- credits -->

| Pack | Name | Source | Artist |
| ---- | ---- | ------ | ------ |

<!-- /credits -->
