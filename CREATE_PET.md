# Create a TinyWorld pet

> To import a community pet from Petdex, follow the [import guide](assets/pet-imports/README.md).
> Use the original artwork for imported pets. The four-sheet workflow below describes how Boggo was
> created and how to maintain its artwork or design an original character for TinyWorld.

TinyWorld plays a different WebP animation for each state. The sprite tool converts four pose sheets
into 12 animations.

## 1. Draw four pose sheets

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

Boggo's original workflow used AI to generate the sheets. To adapt the example prompt for
`idle-walk-run.png`, replace the character description at the end.

```text
Original pixel-art sprite sheet for TinyWorld, a desktop pet game.

Output one RGBA PNG with a genuinely transparent alpha background: no white background, checkerboard, text, labels, border, grid, scenery, floor, shadow, particles, watermark, or extra characters.

Layout: EXACTLY 4 columns x 3 rows = 12 equal square cells (4:3 image). One full-body character per cell, centred, the whole body inside its cell with a clear transparent margin. Face RIGHT in every frame. Same size, colors, anatomy and accessories in every frame.

Style: cute compact chibi side-view mascot, crisp flat pixel-art clusters, 12-18 flat colors, clean dark outline, no gradients, blur, anti-aliasing or noise.

Row 1 IDLE: standing calmly, gentle breathing; frame 3 blinks.
Row 2 WALK: 4-phase gait moving right: near leg forward, far leg passing, far leg forward, near leg passing.
Row 3 RUN: same four phases with a longer stride, body leaning forward; legs keep their normal length.

Character: [NAME], an ORIGINAL [SPECIES/CREATURE].
Design: [COLORS, SHAPE, FACE, ACCESSORIES].
Anatomy in EVERY cell: [for example: TWO arms attached at the shoulders and TWO legs]. Never drop, merge, duplicate or float a limb.
```

For the other sheets, adapt the character description in an existing `prompt.txt`, such as
`assets/sprite-sources/boggo/prompt.txt`. Follow these pose directions.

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

## 2. Add the sheets to the project

1. Create `assets/sprite-sources/<name>/`. Use a lowercase name such as `nori`.
2. Save the four sheets under the exact filenames above. Record the prompts in `prompt.txt`. Replace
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

   Leave out `reuse`, `recolor` and `fill` unless you need [small frame corrections](assets/sprite-sources/README.md#edit-a-pose).

4. Generate and validate the pack from the repository root.

   ```powershell
   node scripts/prepare-sprites.mjs --pet=nori
   pnpm test:sprites
   ```

The script writes `assets/sprites/c-nori/pet.json` and 12 WebP strips, each with four frames side by side.
Edit the source sheets because the next run overwrites generated files in `assets/sprites/`.

## 3. Review before pushing

Open [the sprite viewer](assets/sprite-sources/index.html) in a browser and inspect every frame.

- Count the limbs. Legs should keep their length during a run. A side view should show one eye.
- Check that `walk` and `run` show four distinct alternating leg positions.
- In `dragged`, check the limb attachments and make sure the legs hang down.
- In `climb`, check that the pet reaches toward the wall on the right.
- Look for clipping, opaque backgrounds and changes in color, accessories or size between states.

Run `pnpm test` before pushing to the `test` branch. CI repeats the checks and builds the Windows executable.
