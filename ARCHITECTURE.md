# TinyWorld architecture

## Ownership and dependencies

- `apps/desktop/src-tauri` builds one Windows executable. The default process hosts the overlay. The `--ui` process hosts the Settings, Chat, Import and Notes windows on demand.
- `crates/overlay` calls `crates/sim`, `crates/assistant` and `crates/backend`. It owns the message loop, monitor geometry, rendering, input, IPC and background work.
- `crates/core` holds the types the other crates share: settings, geometry, windows, media, preview, localized text and text folding. It performs no file or network access.
- `crates/sim` implements deterministic behavior from inputs such as elapsed time and world state. It depends only on `crates/core`, and CI tests both on Ubuntu. Keep Win32, rendering and network calls out of simulation code.
- `crates/backend` re-exports the core types and handles persistence, settings, weather, screen time, music, window enumeration and update services. It has no dependency on the overlay or the assistant. Win32 code stays here because window tracking, weather and updates share one event type.
- `crates/assistant` turns commands given to a pet into actions and asks Gemini for chat replies. It depends on `crates/backend` for reminders, the playlist and media control.
- `packages/core` defines TypeScript types, translations, events and pack validation. `packages/sim` shares weather, calendar and dialogue helpers between Settings and the website.

## Desktop UI

Under `apps/desktop/src`, dependencies flow from `app/` through `windows/` to `features/` and finally `components/` and `shared/`. Each HTML page loads its own entry point. Windows compose features through `@/features/<name>`. A feature owns its components, hooks, utilities and API calls. Use relative imports within the feature. Put cross-feature orchestration in the window and reusable code in shared modules. ESLint checks alias boundaries.

The command wrappers live in `shared/tauri`. Common settings commands live in `shared/settings/api.ts`. Each entry imports `styles/tokens.css` before its window stylesheet.

## Runtime

```
tinyworld.exe (overlay, always running)                    tinyworld.exe --ui (while a UI window is active)
  crates/core/: shared types and text
  crates/sim/: simulation
  crates/overlay/: DirectComposition, mouse, tray  <-- local connection (127.0.0.1) -->  Tauri + React windows
  crates/backend/: settings, weather, screen time, updates, window list
  crates/assistant/: commands and chat
```

- **Two processes, one exe**: `tinyworld.exe` without arguments is the overlay. It owns the tray, the
  settings and every background thread. Opening a UI window starts `tinyworld.exe --ui`, a Tauri
  process that only shows those React windows. Starting it and WebView2 takes about a second, so the overlay
  starts it early with the window built but hidden: when the tray icon is clicked (dropped again if the menu
  closes without Settings…) and, with chat on, when the cursor rests on a pet for a moment (dropped after
  15 s away from the pets). A PC with a single core or less than 1 GB of free memory skips this and opens the window up
  to a second later. Closing a window only hides it and reloads the page, so opening it again is
  instant; once no window has been shown for a minute the process exits, taking WebView2 with it. Every
  command from the feature APIs or shared settings goes through one Tauri command `call` to the overlay over a local TCP
  connection (random port, a secret key passed to the child at start); events (settings changed, weather,
  updates, preview state) come back the same way. The overlay is single instance; opening the app again
  shows hidden pets.
- **Title bar**: the React windows have no frame from Windows. `WindowBar.tsx` draws the bar, `src-tauri/src/ui.rs` creates the
  windows and fits them into the work area at high display scales, and `frame.rs` asks Windows 11 for round corners.
- **Drawing** (`crates/overlay/src/gfx.rs`, `view.rs`): one transparent window without its own bitmap
  (`WS_EX_NOREDIRECTIONBITMAP`); DWM composes a tree of DirectComposition visuals straight onto the screen.
  Each pet has a few small visuals (sprite, dizzy stars, weather around it, speech bubble)
  whose surfaces are redrawn with Direct2D only when they change: a new frame, a new line of text. Walking
  only moves a visual. Frames are uploaded to the GPU once (shrunk beforehand when the pet is drawn smaller
  than the frame, so thin lines don't break up); only the 1-bit alpha masks used for hit-testing stay in RAM.
  The graphics driver gets no threads of its own (`ONE_THREAD` in `gfx.rs`): on PCs with one or two cores they took
  the time the pets need. Without a usable GPU the processor draws through WARP.
  Text uses DirectWrite, the weather icon on the temperature tag is an SVG drawn by Direct2D, and a bubble
  fades in with a DirectComposition animation. Sprites are embedded in the exe at build time.
- **Loop** (`crates/overlay/src/app.rs`): one thread handles window messages, reads the cursor about 60 times a
  second (`GetCursorPos`, plus Ctrl and the mouse buttons) and steps the simulation 30 times a second
  (`FixedStep`). While a pet walks, flies, is dragged or reels it draws at the rate picked under Smoothness
  in Settings, between two steps (`StepBlend`): 30 fps on a timer, or 60 fps (the default) or the display's
  own rate in step with the display (`DwmFlush`; at 60 fps on a faster display some refreshes are
  skipped). When the whole group stands still it only wakes when a pet changes frame; when everyone sleeps
  it stops drawing entirely and only the cursor is read.
- **Click-through**: the window lets the mouse pass (`WS_EX_TRANSPARENT`) except while the cursor is over a
  visible part of a pet (by sprite alpha, not while Ctrl is held) or a pet is being dragged; then it takes
  clicks without taking focus. A pinned note whose eye is pressed takes the mouse only on
  that eye (`Stickies::follow`). `WS_EX_TOOLWINDOW` keeps Chrome and Edge from treating the overlay as a
  window covering the page (Google Meet would turn off shared video).
- **Windows** (`crates/backend/src/window_list.rs`): Windows reports whenever a window opens, closes, moves
  or changes stacking order (`SetWinEventHook`); a background thread batches these, reads the window list at
  most 30 times a second and only passes it on when something differs, sleeping when nothing changes (it
  rereads every 2 seconds in case something was missed). It only takes the visible frame (DWM, without the
  transparent border), the stacking order and the class name to skip the desktop and taskbar; it never
  reads titles or content. Minimized and hidden windows, windows on another virtual desktop, tool windows
  and click-through windows are skipped. Windows also reports cursor movement (the same event as a window
  moving), so while the pets sleep it only tracks movement of explorer's windows (the taskbar) and rereads
  every 10 seconds; while the overlay is hidden (fullscreen app) the hook is removed entirely.
- **Terrain** (`crates/sim/src/terrain.rs`): a window's top edge is ground to stand on and its sides are
  walls to climb, except where a window on top covers them. A pet standing on the taskbar or in the air is
  in front of every window; for a pet standing on or climbing a window, the part covered by windows on top
  isn't drawn and doesn't catch the mouse.
- **Overlay window**: transparent, borderless, always on top, no taskbar button, covering the work area
  (minus the taskbar) of one screen, the main screen at startup. It doesn't cover the whole screen because
  Windows would then treat it as a fullscreen app: notifications would be muted, and the pets would keep
  hiding and reappearing. The simulation works in CSS pixels of the overlay (physical pixels divided by the
  DPI scale).
  Windows now and then leaves it below other windows although it still counts as always on top; the thread
  that looks for fullscreen apps notices and raises it again (`window::stay_on_top`).
- **Multiple monitors**: the simulation knows the work areas of the other screens, so pets know which
  edges border another screen. When a pet is dragged, thrown or walks off an edge to a point on another
  screen, the overlay moves there and maps the old coordinates to the new ones (`Remap`). The screens are
  re-measured every second; if the resolution, DPI or taskbar changes or a monitor is unplugged, the
  overlay is reset the same way.
- **Auto-hiding taskbar**: when it slides up, the taskbar covers the bottom edge of the overlay. The
  window-tracking thread reads the taskbar frame together with the window list; if its top edge is above
  the bottom of the work area, pets use it as the ground.
- **Logic** (`crates/sim/src`): no dependency on Windows, tested with `cargo test`. A fixed time step keeps
  behavior independent of fps; a seeded RNG makes random behavior testable.
- **Weather** (`crates/backend/src/weather.rs`): with a city chosen, the overlay asks Open-Meteo at
  startup, when the city changes and then every 30 minutes; on errors it waits 1 minute, doubling each time
  up to 30 minutes, and only reports the first error. City search (`search_city`) also goes through it.
  `crates/overlay/src/ambience.rs` turns the weather into effects, and handles night time, holiday lines and the
  ghost by the time in the chosen city (IANA time zone); the lunar calendar is computed locally
  (`crates/sim/src/lunar.rs`). Every pet line is built in `crates/sim/src/lines.rs`.
- **Health** (`crates/backend/src/activity.rs`): a background thread reads the time of the last input
  (`GetLastInputInfo`) and the cursor position every second, without a keyboard hook. `Tracker` (pure
  logic, tested) adds up screen time from the gaps between inputs and decides on break, water and late-night
  reminders; input while the mouse stands still counts as typing. Ctrl+S spam is read in the overlay's
  cursor loop. The overlay only makes the pets talk.
- **Computer load** (`crates/backend/src/vitals.rs`): a thread that only runs while the strip shows something about the
  computer. Once a second (every 5 seconds when nobody is there) it reads the processor, memory, graphics cards
  (performance counters and the driver interface behind Task Manager), network and the frame counter of the screen. None
  of it needs administrator rights.
- **Room on the taskbar** (`crates/backend/src/taskbar.rs`): the strip stands between the buttons of the taskbar, in a
  small window beside the overlay, which ends above the taskbar (`crates/overlay/src/strip_window.rs`). The taskbar is
  the owner of that window: while Start or Search is open, Windows 11 lifts the taskbar above all other windows and only
  takes along what belongs to it. An owner shares its input queue, so the window has a thread of its own that is never
  busy. The places of the buttons come from UI Automation; once a second the thread compares what usually changes with
  them, and only reads them again when that did. Where the taskbar has no lasting room (it hides by itself, stands
  upright or is full) the strip goes to the top right of the screen.
- **Files** (`crates/backend/src/files.rs`, `files/`): a drop starts `tinyworld.exe --files`, a worker that ends with
  its job, so codecs, large pictures and the models for backgrounds and Vietnamese text (`assets/models/`) never stay
  in the memory of the overlay, and a broken file cannot take the pets down. Both talk in lines of JSON over the
  pipes, passwords for archives included; when its input ends the worker removes the passing file and stops. Windows does the pictures (WIC), the
  videos (`MediaTranscoder`) and finds the lines of a text; `rten` runs the models on the processor, the same on any
  version of Windows. `flate2` packs and unpacks the zips, `sevenz-rust2` the 7z archives, and `lopdf` joins the PDFs. Results get their name once they are whole
  and on the drive, and never replace a file. `tidied.json` holds what **Tidy up** moved, for **Undo**.
- **AI limits** (`crates/backend/src/ai_limits.rs`): asks the installed tools themselves, `claude -p /usage`,
  `codex app-server` and `agy -p /usage` (Antigravity), every 5 minutes while the strip shows them or a pet tells about
  limits. Each is asked on a thread of its own, so one that hangs (it is ended after 40 seconds) holds up neither the
  others nor the buttons. They run without a window and call no model; should Claude Code or Antigravity report a cost, it
  is not asked again. When Claude Code tells no limits, `claude auth status` says whether it is signed out or uses an API
  key, which has none. Antigravity is asked `agy login --status` first: signed out, `/usage` would open the page to sign
  in and wait for it. The app never touches the sign-in files: signing in opens `claude auth login`, `codex login` or
  `agy login` in a console window and asks again once that is closed. A limit is shown when the tool tells it, so what a
  plan has is not written down here: Antigravity has a week for each group of models and, with a larger plan, also five
  hours. The strip shows the group of its own models.
- **Work** (`crates/backend/src/work.rs`, `work/`): reads the open tasks of the user from an OpenProject server. It only
  sends what the user does with a task: a comment (`Work::reply`), the pictures in it (`Work::picture`) and another status
  (`Work::set_status`), once and never again by itself. A status is only changed when it still is the one the user saw:
  the server refuses a change of a task that is not the last one that was read (`lockVersion`), which is then read again.
  A reading that began before something was sent is thrown away. The server needs most of a second to tell which statuses
  are allowed, so the page asks for them when a task is opened. `tracker.rs` reads the comments every time, four tasks at
  once, because the server does not mark a task as changed when a comment is edited; with more than 40 tasks it only
  reads those that changed. It follows no
  redirects, and sends the token to no address but the one it was given for, after an OpenProject answered there
  without it. The same comment again, after nobody knew whether it arrived, is only sent when it is not there. `text.rs` turns the HTML that the editor of
  the server leaves in its text into Markdown. Who wrote a comment is only kept as "the user" or "somebody else". Errors
  never hold the address, so it does not end up in the log. The user connects in Settings (`features/work`), and the
  Notes window then has a Work page beside the notes. That window stays ready out of sight (`Ipc::keep_notes`), so that a
  task is there at once. A pinned task is a sheet of paper on the screen without its text,
  and a pet that tells news says only numbers, because others may see the screen. A click on either opens the task. The
  strip on the taskbar can have the tasks too, with a card that lists them by priority (`vitals_panel.rs`). They stay
  there when the user turns off the rest of the strip.
- **Tasks on the phone** (`crates/backend/src/work/phone.rs`, `telegram.rs`, `paper.rs`, `print.rs`): off until the user
  gives the token of a Telegram bot of their own and a password. The bot answers one person, who is known by a code of six
  digits that Settings shows for ten minutes; others hear nothing. Messages hold only numbers and words of the app. A task
  comes as a PDF that is encrypted with AES-256 before it leaves the computer. The password never goes through Telegram
  and is in the Credential Manager like the token. Pictures are only read when they were added to a task on the work site;
  when the site keeps them elsewhere, one redirect is followed without the token. Every PDF is deleted from the chat after
  a day, as long as the app runs, or when the user disconnects. The phone can only look: its commands
  (`replies.rs`) list, send and delete PDFs or read the work site again, and nothing it sends reaches that site. News goes there only while the computer is locked or was not touched for five minutes. `print.rs` lets
  DirectWrite set the text and puts the letters it used into the PDF.
- **Chat** (`crates/assistant/src/chat.rs`, `gemini.rs`, `apps/desktop/src/windows/chat/`): a React window (`chat.html`)
  in the Tauri process, built hidden ahead of time (see above) and only hidden again when it closes; the page
  reloads then, so the next chat starts fresh, and the chatting pet walks again. The chat window builds the
  message to send (the character's personality, the local time, the last 6 turns, `features/assistant/utils/prompt.ts`); the overlay
  checks the send limits (`Limiter`), then calls the endpoint gemini.google.com uses when signed out
  (`gemini.rs`: sends only the question plus `rt=c` and the User-Agent of a browser, without which Google answers with an
  error, no other headers, no page scraping;
  Google picks the model). With `rt=c` Google sends the answer in growing pieces; each one goes to the chat
  window (`chat-partial` event), which types the answer out as it arrives; links, pictures, follow-up
  questions and the Copy button show once it is complete. Markdown answers are parsed into blocks
  (`markdown.ts`) and drawn with React, never as raw HTML.
- **Tasks shortcut** (`crates/overlay/src/quick_key.rs`): registered with `RegisterHotKey`, so Windows only reports that one
  combination and no keyboard hook is needed. It is released while a fullscreen app hides the pets and while Settings
  records a new combination.
- **Language** (`packages/core/src/i18n/`): all user-facing text is in `vi.json` and `en.json`, shared by
  the React windows and Rust (`i18n.rs` embeds both files at build time: pet lines, tray menu, chat window
  title, error messages). `{name}` placeholders are filled in when used. Add new text to both files; a
  missing entry fails typecheck and tests. By default the app follows the Windows display language
  (Vietnamese for Vietnamese, English otherwise). Built-in calendar events whose name and line haven't been
  edited (`preset`) show in the current language.
- **Settings window** (`apps/desktop/src/windows/settings/`): a React page (`settings.html`) in the Tauri process, opened
  from the tray.
- **Import window** (`apps/desktop/src/windows/importer/`): a React page (`import.html`) opened from the Pets section. The
  conversion is shared with `scripts/import-pet.mjs` (`packages/core/src/petImport.ts`) and runs in a Web Worker,
  rebuilding only the states that changed. Petdex pets are fetched by the overlay (`petdex.rs`: only from
  petdex.dev and assets.petdex.dev, with size limits); zips are read in the page (`packages/core/src/zip.ts`). On
  save the overlay writes the pack to a staging folder, loads it exactly like a bundled pack, and only then swaps
  it in (`user_pets.rs`), so a broken pack never replaces a working one.
- **Data** lives in `%APPDATA%\com.tinyworld.app\`, written to a temp file and then renamed:
  - `world.json`: each pet's position, facing and whether it's asleep (the id is the pack folder name).
    Saved every 30 seconds (only when something changed) and on **Quit**; an abrupt shutdown loses at most
    30 seconds.
  - `settings.json`: the characters on screen (`pets`, pack folder names in the order they were picked),
    pet size, speed, language (`language`: `auto`, `vi`, `en`), city (name, coordinates, time zone), the
    World tab toggles and the event calendar (`occasions`, at most 30 events). If it's edited by hand with
    bad values, the app clamps them to the allowed range, drops duplicate names, drops pets beyond 3 and
    events on dates that don't exist; missing packs are skipped, and if none are left the default pet
    (Boggo) is used. Files from older versions (`pet`, a single character; no World tab entries yet) still load.
  - `weather.json`: the last weather fetched, so starting the app offline can still use it if it's less
    than 3 hours old.
  - `pets\u-<name>\`: each imported pet (at most 60): `pet.json`, `atlas.webp`, the original sheet
    (`source.webp` or `.png`, to edit it again) and `import.json` (name, source, artist and the frame choices).
  - `stats.json`: per day for the last 30 days: screen time, the longest stretch (ms) and the number of
    breaks; only there when screen time tracking is on. Written every minute (when something changed) and
    on quit; the clear button in the Health tab overwrites it with empty data.
  - `tinyworld.log`: errors from Rust (chat, weather, updates, Win32) and panics, one timestamped line
    each, local time. Release builds have no console, so this is the only place they end up. Over 1 MB it is
    renamed to `tinyworld.old.log` and a new file starts. It never leaves the computer.
  - `said.json`: the event lines and the ghost already seen today and the last update announced, so
    reopening the app doesn't say them again.
  - `focus.json`: the plan for focus sessions, the rounds and minutes done, and the decorations earned and in use. A
    running session is not saved. The daily quests are part of `tackle.json`.
  - `ai-limits.json`: the limits of the AI tools that a pet told to be almost used up and when they start again,
    so that it tells each only once.
  - `work.bin`: the address of the work site, the tasks read from it and which phone is connected, encrypted for the
    Windows account (`work/vault.rs`). The tokens and the password for the PDFs are in the Credential Manager of Windows. Backups leave all of it out.
  - `tidied.json`: where the files of folders that a pet tidied were before, to put them back.
  - `vitals.json`: where the user dragged the strip with the load of the computer, on the taskbar and on the screen.
  - `before-restore\`: the data a restored backup replaced. `crates/backend/src/backup.rs` writes backups as a plain zip,
    checks one completely before unpacking it to `restore.ready\`, and swaps the data at the next start, before any store
    loads. A swap cut off half-way finishes at the start after that.
  - **Start with Windows** isn't stored here but as the `TinyWorld` value in
    `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (pointing to the running exe).

- **Notes** (`apps/desktop/src/windows/notes/`) uses `features/notes` to edit the notebook. The backend persists `notes.json` and stores image attachments in `notes-images/`. The overlay draws pinned notes. See `crates/backend/src/notes.rs`.
- **Updates** compare the current version to the latest published release. The backend downloads and verifies the installer before handing off to NSIS. See [Release and update behavior](docs/releasing.md#in-app-updates).

## Overlay internals

A transparent window covers a monitor's work area. With `WS_EX_NOREDIRECTIONBITMAP`, the Desktop
Window Manager composites the visual tree directly. Each pet has a group of visuals for dizzy stars,
the sprite, weather and the speech bubble. Each visual has a surface sized to its contents.
A frame change redraws the surface. Moving a pet only updates the visual offset and calls `Commit`.

### Source map relative to crates/overlay

| File                                                | Responsibility                                                                                                                                                                                                                                                                     |
| --------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `../sim/src/`                                       | Pet simulation ported from `packages/sim`, including fixed time steps, terrain, state machines, groups, weather, lunar dates, events and dialogue. Tests live in `../sim/src/tests/`.                                                                                              |
| `src/app.rs`                                        | Startup, main loop, messages, simulation steps, rendering, tray and `world.json` persistence                                                                                                                                                                                       |
| `src/app/`                                          | The rest of `App`, one file per area: `pets`, `pointer`, `screen`, `chat`, `notes`, `tasks`, `music`, `focus`, `fishing`, `vitals`, `previews` and `debug`                                                                                                                         |
| `src/view.rs`, `bubble.rs`, `dizzy.rs`              | Per-pet frames, window occlusion, swaying, stars, speech bubbles and hit testing                                                                                                                                                                                                   |
| `src/weather.rs`, `tag.rs`, `ghost.rs`              | Local weather effects, temperature labels and the ghost                                                                                                                                                                                                                            |
| `src/ambience.rs`                                   | Live and simulated weather, nighttime, holidays, reminders, update notifications and Preview                                                                                                                                                                                       |
| `src/interaction.rs`                                | Clicks, drags, throws and double-clicks                                                                                                                                                                                                                                            |
| `src/sprites.rs`, `assets.rs`, `build.rs`           | Manifest loading, frame extraction, masks and embedding sprites in the executable at build time                                                                                                                                                                                    |
| `src/ipc.rs`, `commands.rs`                         | UI process connection and commands for Settings and chat                                                                                                                                                                                                                           |
| `src/room.rs`, `music_corner.rs`, `study_corner.rs` | Drawing at the ends of the ground: the grid both share with the room of the music corner, and the clock of a focus session with its decorations. Who sits where is in `../sim/src/world/corners.rs`                                                                                |
| `src/focus.rs`, `../sim/src/focus.rs`, `quests.rs`  | Focus sessions with their rewards (store and rules) and the rules of the daily fishing quests                                                                                                                                                                                      |
| `src/strip_window.rs`                               | The window for the strip on the taskbar and for the card of a job with files, which belongs to the taskbar and hands the mouse on to the overlay                                                                                                                                   |
| `src/vitals_panel.rs`                               | The strip with the load of the computer and its card: what they say, where they stand and how they are drawn                                                                                                                                                                       |
| `src/app/files.rs`, `app/files/scale.rs`            | Files for a pet, from the boxes that come up while they are held to the result, and the sizes a video can be dragged to                                                                                                                                                            |
| `src/drop_target.rs`                                | Takes files dragged from other programs with OLE. The overlay lets the mouse through, except while files are held near a pet                                                                                                                                                       |
| `src/file_scene.rs`, `file_scene/`                  | Drawing for files: the boxes, the sheet of paper and the card with the work. It exists only while there are files                                                                                                                                                                  |
| `src/app/ai.rs`, `src/hook.rs`                      | News from Claude Code and Codex. Their hooks (`../backend/src/ai_hooks.rs`) run `tinyworld.exe --ai-news <tool>`, which finds the window of the tool (`ai_news.rs`) and passes the news on to the overlay with `WM_COPYDATA`; `ai_alerts.rs` decides when a limit is worth telling |
| `src/app/work.rs`                                   | The work site: sheets of paper for pinned tasks, what a pet says about news, and the way to the task in the Notes window                                                                                                                                                           |
| `src/tray.rs`, `tray/menu.rs`                       | Tray icon and its menu, a small window of its own, on their own thread                                                                                                                                                                                                             |
| `src/gfx.rs`, `window.rs`, `screens.rs`             | Direct2D, DirectComposition, overlay windows and monitor enumeration                                                                                                                                                                                                               |

See [Development](DEVELOPMENT.md#development-ipc) for the debug protocol.
