# Developing TinyWorld

## Requirements

- Node.js 22+, pnpm 11+ (pnpm 10 switches itself to the version in `packageManager`)
- Rust (`x86_64-pc-windows-msvc` toolchain) and Visual Studio Build Tools (C++). The
  `x86_64-pc-windows-gnu` toolchain also builds, but the linker warns about merging manifests; CI uses MSVC.
- WebView2 Runtime for the Settings and chat windows (preinstalled on recent Windows 10/11)

## Running in dev

```bash
pnpm install --frozen-lockfile
pnpm dev:desktop   # the first Rust compile takes a few minutes
```

Look for the tray icon. See [Controls](docs/controls.md) for interactions. A development build uses `%APPDATA%\com.tinyworld.app.dev` and can run alongside the installed copy. Leave startup registration off while testing to avoid pointing the Windows Run key at a development binary.

## Commands

| Command                          | Purpose                                                          |
| -------------------------------- | ---------------------------------------------------------------- |
| `pnpm check`                     | Check formatting, lint, type checking and JavaScript tests.      |
| `pnpm rust:check`                | Verify Rust formatting and run Clippy.                           |
| `pnpm rust:test`                 | Run workspace tests, then the Tauri shell separately.            |
| `pnpm dev:desktop`               | Launch Vite, the overlay and on-demand UI.                       |
| `pnpm build:desktop`             | Build the executable and NSIS installer under `target/release/`. |
| `cargo run -p tinyworld-overlay` | Run the overlay alone for faster iteration.                      |
| `pnpm test:sprites`              | Check generated sprite packs, imports and fish assets.           |
| `pnpm render:ponds`              | Render the website's pond previews on Windows.                   |
| `pnpm prepare:website`           | Rebuild shared website data and asset references.                |

## Layout

```
TinyWorld/
├── assets/
│   ├── icon.png          # the app's source logo
│   ├── sprites/          # sprite packs the app runs: <pack>/pet.json + WebP
│   └── sprite-sources/   # four pose sheets and prompts for each character, plus an animation viewer
├── packages/
│   ├── core/             # types shared by Rust and TS, event names, the vi/en text files, reading pet.json
│   └── sim/              # TS helpers for Settings and the landing page: weather, lunar calendar, pet lines
├── crates/
│   ├── assistant/        # commands given to a pet, chat with Gemini
│   ├── backend/          # Rust without UI: settings, saved state, weather, screen time, updates, window list
│   ├── core/             # types shared by the Rust crates: settings, geometry, windows, media, localized text
│   ├── overlay/          # DirectComposition drawing, mouse and tray
│   └── sim/              # Rust pet simulation
├── apps/desktop/
│   ├── src/              # four React windows
│   └── src-tauri/        # tinyworld.exe: starts the overlay; `--ui` runs the Tauri process for those windows
└── scripts/              # normalize sprites from source pose sheets, generate icons
```

See [Architecture](ARCHITECTURE.md) for ownership and dependency direction.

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

- `debug_open` also accepts `{"window":"settings"}`.
- `debug_rebuild` rebuilds the overlay graphics resources.
- `debug_click` clicks at `x` and `y` in CSS pixels of the overlay without the real mouse, which also works while the screen is locked.
- `debug_files` stands in for files dragged from Explorer. `{"over":0,"paths":[...]}` holds files over the pet at that index and `{"over":null}` takes them away, `{"hold":[x,y]}` moves them and `{"drop":[x,y],"paths":[...],"index":0}` drops them. `{"pause":true}` pauses the pets like the tray menu and `{"type":"abc"}` fills in a password. It returns the boxes, the sheet and the card with their places.

Use a loopback connection to the reported port. Send the handshake first, then newline-delimited JSON such as `{"id":1,"call":"debug_state","args":{}}`. Keep the token and profile data out of logs, screenshots and commits.

## Try another display scaling

Development builds of the overlay read `TINYWORLD_SCALE`, from `0.5` to `4`, and draw as if Windows used that scaling: `$env:TINYWORLD_SCALE = '1.5'` for 150%. It does not change the Tauri windows, so check those with the real setting of Windows.

## Capture a WebView2 window

In a dedicated PowerShell session, set `$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9223'` before `pnpm dev:desktop`. Open the window from the tray or through development IPC. Inspect `http://127.0.0.1:9223/json/list` and connect to the page's `webSocketDebuggerUrl`. Wait for fonts and content, then call `Page.captureScreenshot` with `{"format":"png"}`. Compare each tab at 100% scaling using matching data, time, focus and animation frames. Close the test app and shell when finished.

## Landing page

[`website/`](website/) is a static landing page (Vietnamese at `/`, English at `/en/`): the app's real
pets living on a miniature screen, a weather demo, the character lineup and a button to download the
latest version. Editing the text and rebuilding it (`pnpm prepare:website`): [website/README.md](website/README.md).

## Testing

Run the Tauri shell separately. Building its tests with the rest of the workspace can prevent the overlay test executable from starting.

```bash
pnpm typecheck
pnpm test                                               # sprite packs, chat markdown, vi/en text files, weather, lunar and event calendar helpers
cargo test --locked --workspace --exclude tinyworld     # see below
cargo test --locked -p tinyworld                                 # the Tauri shell, on its own (sharing one build breaks the other tests' exe)
```

`tinyworld-sim` tests the state machine, pet groups, Quiet mode, terrain, cursor interaction, screen changes,
world snapshots, weather, lunar and event calendars, fishing and pet dialogue. `tinyworld-overlay` tests
sprite packs, mouse handling (drag, throw, double-click) and the ghost's flight. `tinyworld-core` tests DPI coordinates, neighboring screens, coordinate mapping between
screens, setting ranges and defaults, and language. `tinyworld-backend` tests the window list, saved state, Open-Meteo parsing, screen time and reminders,
Ctrl+S spam, update parsing and installer SHA-256, imported pets (ids, staging and swapping folders, Petdex links),
the log file and the registry. `tinyworld-assistant` tests command parsing, app matching, chat send limits, chat window position,
Gemini reply parsing, suggested questions and chat images.

`pnpm test` includes `pnpm test:sprites` (the sprite scripts: `prepare-sprites.mjs --check` on Boggo,
`import-pet.mjs --check` on the imported packs), `pnpm test:chat` (chat markdown and
message building) and the Vitest suites in `packages/*` and `apps/desktop`.

To measure CPU and RAM over a long run (leak check) or on battery, start the app and run
`powershell -ExecutionPolicy Bypass -File scripts/measure.ps1 -Minutes 480 -Every 60`: it adds up
`tinyworld.exe` (the overlay, plus the Settings/chat process and its WebView2 processes while one of those
windows is open), writes one CSV row per sample (with AC/battery and charge) and prints a summary at the
end.
