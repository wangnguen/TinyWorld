# TinyWorld

TinyWorld brings up to three little companions to your Windows desktop, where they climb windows, go fishing and remind you to take breaks.

![Boggo walking, running and jumping](docs/media/boggo.gif)

## Download

Open [Releases](https://github.com/wangnguen/TinyWorld/releases) and choose a Windows x64 download. If there is no release listed yet, see [Development](DEVELOPMENT.md) to run from source.

- **Setup** installs TinyWorld and adds shortcuts. Look for the tray icon after launch.
- **Portable** runs directly. Both versions use WebView2 for the interface. Using the in-app updater from a portable copy installs the app.

Windows SmartScreen may warn about an unfamiliar executable. Confirm you downloaded the file from this project and compare its SHA-256 with `SHA256SUMS.txt` before running it.

## Features

- Drag pets between windows, give them a quick toss or let them find their own perch. Hold Ctrl to click through a pet.
- Choose a city in **Settings > World** for local weather and daylight. Add dates to the calendar to see pets celebrate.
- Open **Fish book** to browse catches, sell fish and try new rods and ponds.
- Right-click a pet for **Tasks**. Enable optional chat under **Settings > Pets**. Keep notes on the desktop or set a reminder.
- See the load of the computer and what is left of the limits of Claude Code, Codex and Antigravity on the taskbar.
- Let a pet tell you when Claude Code or Codex is done or waits for you, and click it to get there.
- Read your open tasks from an OpenProject server beside your notes, answer comments, change their status, and keep the tasks on the desktop or the taskbar. A Telegram bot of your own can show them on your phone, in PDFs locked with a password.
- Drag files to a pet and drop them in a box to shrink, convert or trim them, cut out a picture or tidy up a folder. Files stay on your computer.
- Turn on screen time, break and water reminders under **Health**. These options are off by default.

<p>
  <img src="docs/media/pets.png" alt="Choose up to three pets in Settings" width="286">
  <img src="docs/media/tasks.png" alt="Search box for tasks in the pet window" width="234">
</p>

See the [interaction guide](docs/controls.md) for tray controls, gestures and reminders.

## Characters and importing pets

TinyWorld includes Boggo the coder frog, Cụt the penguin and Rơm with a straw hat. Pick your companions under **Settings > Pets**. At least one stays on screen.

You can import more pets yourself: **Settings… → Pets → Import pet** opens a window that takes a Petdex link, a zip
downloaded from Petdex, or a folder with `pet.json` and its spritesheet. It converts the pet the same way the script
does, then lets you pick frames for each state (flip, reorder, add a motion), set the height and resize rows drawn at
another scale, with all 12 states playing as you edit. A strip on top walks the pet back and forth as on the desktop;
if it walks backwards (some sheets draw both running rows facing left), switch which way the art faces. Saved pets
show up in the Pets grid with a gold dot (the artist credit is in the tooltip) and can be edited or deleted from the
same window.

Petdex imports belong to their respective artists and are outside TinyWorld's license. See the [sprite guide](docs/sprites.md) for the pack format and artwork review process.

## Documentation

- [Development and testing](DEVELOPMENT.md)
- [Architecture and data storage](ARCHITECTURE.md)
- [Roadmap](docs/roadmap.md)
- [Builds, releases and updates](docs/releasing.md)

## Contributing

Read the [contributor guide](CONTRIBUTING.md) before opening a pull request. Use the [security policy](SECURITY.md) to report vulnerabilities privately.

## License

TinyWorld is distributed under the [Apache License 2.0](LICENSE).

## Thanks and credits

Thanks to the contributors to earlier versions of TinyWorld, the [Petdex](https://petdex.dev) community and the artists who share their work there. Weather data comes from [Open-Meteo](https://open-meteo.com/) under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Backgrounds of pictures are removed with [U²-Net](https://github.com/xuebinqin/U-2-Net) by Xuebin Qin and others, and text on photos is found and read with models of [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) and [Tesseract](https://github.com/tesseract-ocr/tessdata_best), all under the Apache License 2.0.
