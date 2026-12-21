# Original TinyWorld characters

This directory holds the four pose sheets for each original character. Keeping the large source
images outside `assets/sprites/` prevents Vite from bundling them with the app.

| Character | Design                                                                                                     | Runtime pack                    |
| --------- | ---------------------------------------------------------------------------------------------------------- | ------------------------------- |
| Boggo     | Moss-green coder frog with tired eyes, a charcoal hoodie and a brown coffee cup                            | `../sprites/c-boggo/` (default) |
| Cụt       | Midnight-purple penguin with a cream face, pink cheeks and a teal hoodie                                   | `../sprites/c-cut/`             |
| Rơm       | White creature in an orange shirt and blue overalls, with a gray mouse on a straw hat tied with a blue bow | `../sprites/c-rom/`             |

Boggo was created with the built-in imagegen tool on 2026-09-28 and redrawn in the four-sheet
layout on 2026-11-11. On 2026-12-02, [Petdex imports](../pet-imports/README.md) replaced 31 earlier
characters. Cụt and Rơm were drawn from references with Codex on 2026-12-10.
See [Create a TinyWorld pet](../../CREATE_PET.md) for the original workflow.

Boggo is the default when no pack is selected or the selected pack is unavailable. The `--check`
command verifies `DEFAULT_PACK` in both `crates/overlay/src/sprites.rs` and `apps/desktop/src/shared/sprites/sprites.ts`.

## Source files

Keep exactly these files in each character directory. Omit backups and numbered variants.

| File                     | Contents                                                                                      |
| ------------------------ | --------------------------------------------------------------------------------------------- |
| `idle-walk-run.png`      | 4 × 3 grid with `idle`, `walk`, `run`. Use this sheet as the visual reference for the others. |
| `sleep-react-fall.png`   | 4 × 4 grid with `ref`, `sleep`, `react`, `fall`                                               |
| `dragged-land-dizzy.png` | 4 × 4 grid with `ref`, `dragged`, `land`, `dizzy`                                             |
| `climb-perch-jump.png`   | 4 × 4 grid with `ref`, `climb`, `perch`, `jump`                                               |
| `prompt.txt`             | Prompts used for each sheet                                                                   |
| `palette.json`           | The pack's 24-color palette, written each time the pack is generated                          |

The `ref` row repeats the standing pose for scale measurements and stays out of the pack.
Use square cells with transparent backgrounds. The tool cuts along transparent gaps between
poses, so the spacing can vary slightly.

Face right in every frame. Use four gait phases for walking and running. Start with the near leg
forward, pass the far leg, put the far leg forward, then pass the near leg. Lengthen the stride
when running while keeping leg length constant. Attach arms at the shoulders. Shade the far leg
slightly darker and keep it visible. Specify four-legged or limbless anatomy explicitly in the prompt.

For `climb`, keep the body upright, reach up and push against an invisible wall on the right.
For `perch`, let the legs hang over the window edge. Put spiral eyes in the first `dizzy` frame.
The app displays only that frame and adds swaying and stars.

## Preview

Open [the viewer](index.html) directly over `file://` in a browser. It works without Tauri.
Play or pause, switch animations, change speed, inspect individual frames and use the checkerboard
background to check transparency. The viewer loads images from `../sprites/` using the generated
`gallery-data.js` index.

## Rebuild packs

Run these commands from the repository root.

```powershell
node scripts/prepare-sprites.mjs              # Rebuild original packs and gallery-data.js
node scripts/prepare-sprites.mjs --pet=boggo  # Select one source directory
node scripts/prepare-sprites.mjs --only-new   # Only packs without pet.json
node scripts/prepare-sprites.mjs --check      # Validate without writing files
pnpm test:sprites                             # Run sprite tests and checks, also part of pnpm test in CI
```

The script uses its own PNG decoder and encodes lossless WebP with
[sharp](https://sharp.pixelplumbing.com/), installed by `pnpm install`. It makes no AI calls.
For each entry in `PETS`, it performs these steps.

1. Split each sheet along transparent gaps between rows and between the four poses in each row.
   Reject ambiguous grids and poses touching a cut. Remove pixels with alpha below 128 and stray
   specks, retaining larger detached parts such as ears, hands and antennae.
2. Scale each pose once. Divide `height` (standing height in a 192 px frame) by the height of
   the sheet's `idle` or `ref` row. If any pose overflows, shrink the entire pack further.
   Area sampling favors dark outlines, pupils and mouths to preserve fine details. At a scale
   of 1, copy pixels exactly. Center each pose with its lowest pixel at y = 179.
3. Limit the pack to 24 shared colors or use the fixed `palette`. Remove isolated single pixels
   while preserving dark details. Apply a Kuwahara filter to `dizzy` so stippled shadows stay
   smooth as the held frame sways. Close the 2 px outer outline with the pack's outline color,
   then apply any `reuse`, `recolor` and `fill` rules.
4. Encode each animation as a 768 × 192 WebP strip of four 192 × 192 frames, or use `singleSheet`
   for one 768 × 2304 atlas. Write all 12 animations to `pet.json` and remove unused images.
   Encoding finishes in memory before writing begins, so an encoding failure leaves the old pack intact.

Row order is `idle`, `walk`, `run`, `sleep`, `react`, `fall`, `dragged`, `land`, `dizzy`, `climb`,
`perch`, `jump`. Both `react` and `land` play once. The four `react` frames span 0.5 seconds.
The four `land` frames play at 16 fps over 0.25 seconds. The pack stores all four `dizzy` poses
but plays only the first (`frames: 1`, `fps: 1`).

### What validation covers

`--check` uses the app's `parseSpriteManifest` and `frameRects` to validate manifests, image dimensions,
animation coverage, empty or clipped frames, binary alpha, palette and baseline. It compares each
frame's silhouette with a fresh extraction from the source. Images must be lossless WebP. Keep only
images referenced by `pet.json` because Vite bundles every image in the directory.
A mismatch fails `pnpm test` and CI. Tests also verify the exact source file list above.

## Edit a pose

**Review anatomy by eye.** Regenerating artwork can remove or recolor limbs. The validator cannot
catch these mistakes. Zoom in on every frame and check limb count, colors and the single visible eye
in profile. The generator overwrites edits in `assets/sprites/`.

### Replace a sheet

1. Use the character's `prompt.txt` and `idle-walk-run.png` as a reference. Keep four columns and
   the row order in the table, including the leading `ref` row on the last three sheets.
2. Overwrite the original filename, such as `climb-perch-jump.png`, and update `prompt.txt`.
   Avoid extra `-v2` copies.
3. Run `node scripts/prepare-sprites.mjs --pet=<name>` and compare frames in [the viewer](index.html).

### Replace one row

Prepare a 4 × 2 sheet using the same reference. Put `ref` first and the replacement row second.
Run `node scripts/replace-row.mjs <sheet.png> <row-index> <replacement.png>`. Rows start at zero,
so `climb` is row 1. The script scales the new poses using the two reference rows and replaces
the old poses without changing pixels in other rows. Set `palette: "palette.json"` to preserve
their colors too. Recalculating the palette can shift small details such as a collar or eyes.

### Correct individual frames

Use these `PETS` options for small corrections.

| Field                                | Effect                                                                                                                                                                                     |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `source`, `folder`, `name`, `mouthY` | Source directory, pack directory, display name and mouth row for the chat bubble                                                                                                           |
| `height`                             | Target standing height in a 192 px frame across all sheets                                                                                                                                 |
| `palette`                            | Fixed palette to keep unaffected rows byte-identical. Used for Boggo and 11 characters added on 2026-11-11 after redrawing `climb` and `sleep`.                                            |
| `singleSheet`                        | Combine all 12 rows in `atlas.webp`                                                                                                                                                        |
| `dizzy`                              | Move the clearest dizzy pose to the first slot by column index                                                                                                                             |
| `reuse`                              | Reorder columns to replace a broken frame with another from the same row, e.g. `{ fall: [0, 3, 0, 3] }`                                                                                    |
| `recolor`                            | `{ rows, frames?, box?, colors }` changes selected rows, optionally limited to frames and a `[left, top, right, bottom]` box in 192 px frame coordinates. Use an array for multiple rules. |
| `fill`                               | `[{ row, frame, at: [x, y], box?, color }]` fills the enclosed region containing `at`                                                                                                      |

The tool matches `recolor` and `fill` colors to the nearest palette entry within a tolerance of 24.
Small palette shifts after a sheet change still work. Larger shifts trigger an error so you can update the rule.
