# TinyWorld overlay (DirectComposition)

The main process, `tinyworld.exe` in `apps/desktop/src-tauri`, calls `tinyworld_overlay::run`.
It draws pets with Direct3D 11, Direct2D, DirectWrite and DirectComposition, without WebView2.
Settings and chat use Tauri and React in a separate process (`tinyworld.exe --ui`).
The overlay starts that process on demand and communicates with it through `ipc.rs`.

A transparent window covers a monitor's work area. With `WS_EX_NOREDIRECTIONBITMAP`, the Desktop
Window Manager composites the visual tree directly. Each pet has a group of visuals for dizzy stars,
the sprite, weather and the speech bubble. Each visual has a surface sized to its contents.
A frame change redraws the surface. Moving a pet only updates the visual offset and calls `Commit`.

## Source map

| File                                               | Responsibility                                                                                                                                                                        |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `../sim/src/`                                      | Pet simulation ported from `packages/sim`, including fixed time steps, terrain, state machines, groups, weather, lunar dates, events and dialogue. Tests live in `../sim/src/tests/`. |
| `src/app.rs`                                       | Main loop, messages, pointer sampling, simulation steps, rendering, monitors, tray and `world.json` persistence                                                                       |
| `src/view.rs`, `bubble.rs`, `dizzy.rs`             | Per-pet frames, window occlusion, swaying, stars, speech bubbles and hit testing                                                                                                      |
| `src/weather.rs`, `tag.rs`, `ghost.rs`             | Local weather effects, temperature labels and the ghost                                                                                                                               |
| `src/ambience.rs`                                  | Live and simulated weather, nighttime, holidays, reminders, update notifications and Preview                                                                                          |
| `src/interaction.rs`                               | Clicks, drags, throws and double-clicks                                                                                                                                               |
| `src/sprites.rs`, `assets.rs`, `build.rs`          | Manifest loading, frame extraction, masks and embedding sprites in the executable at build time                                                                                       |
| `src/ipc.rs`, `commands.rs`                        | UI process connection and commands for Settings and chat                                                                                                                              |
| `src/gfx.rs`, `window.rs`, `screens.rs`, `tray.rs` | Direct2D, DirectComposition, overlay windows, monitor enumeration and the tray icon                                                                                                   |

## Run the overlay separately

```powershell
cargo run -p tinyworld-overlay
cargo test --locked --workspace --exclude tinyworld
```

Building the overlay alone is faster than building the full app. If `tinyworld.exe` is beside the
overlay executable in `target/<profile>`, the overlay can launch it for Settings and chat.
The debug version of `tinyworld.exe` loads pages from the Vite dev server started by `pnpm --filter @tinyworld/desktop dev`.

## Development IPC

Development builds store data in `%APPDATA%\com.tinyworld.app.dev`. The local `ipc.json` file
contains the port and connection token. Connect with `{"hello": <token>, "debug": true}`,
then send one `{"id": <number>, "call": <name>, "args": {...}}` request per line.

Alongside all Settings commands, the debug connection supports these calls.

- `debug_state` returns each pet's state, position and current line.
- `debug_pet` targets a pet by `index` and accepts `poke`, `grab`, `drag`, `release`, `say`, `sleepy`, `skill` or `double`.
- `debug_open` opens Settings or a chat with the pet at `index`.
