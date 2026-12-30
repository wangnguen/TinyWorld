# Living with your pets

The app has no window on the taskbar. The first time, the pet appears in the bottom-right corner, standing
on the edge of the taskbar; after that it comes back exactly where it was when the app closed (still
asleep if it was sleeping). Control it with the **TinyWorld** icon in the system tray:

| Item                 | What it does                                                                                                                                                                                                                                                                       |
| -------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Go fishing**       | A pet goes to the pond, or comes back when one is there already                                                                                                                                                                                                                    |
| **Focus**            | Opens the times and the clock of focus sessions in Settings (see [Focus sessions](#focus-sessions))                                                                                                                                                                                |
| **Computer load**    | Shows or hides the strip with the load of the computer and what is left of the limits of Claude Code, Codex and Antigravity (see [Computer load and AI limits](#computer-load-and-ai-limits))                                                                                      |
| **Hide / Show pets** | Hides the pets completely (the app stops its loop and uses no CPU)                                                                                                                                                                                                                 |
| **Pause**            | Pets stand still and the mouse passes through them; click again to bring them back to life                                                                                                                                                                                         |
| **Quiet**            | For 30 minutes, 1 hour or until you turn it off: pets say nothing (chit-chat and reminders are skipped, weather, event and update notices wait until Quiet ends) and walk around much less. Click the lit choice again to turn it off; it also ends on its own when the time is up |
| **Settings**         | Change pets, world effects, health options and fishing. Changes apply immediately.                                                                                                                                                                                                 |
| **Quit**             | Saves the pets' state, then quits                                                                                                                                                                                                                                                  |

The arrow keys, Enter and Esc work in the menu too.

## Settings

- **Pets** lets you select one to three characters, import artwork, change pet size (50–200%), walking speed, motion smoothness, language and startup behavior. It also sets up the strip with the load of the computer and what a pet does with [files](#files).
- **World** sets the city, weather, temperature label, pet dialogue, events and ghost. Preview a weather effect, temperature or ghost here. Click an active preview again to stop it.
- **Health** shows screen time and controls reminders.
- **Focus** runs focus sessions and shows the decorations for the clock.
- **Fish book** includes the catch collection, basket and shop. Three small quests at the top change every day; their coins arrive with the fish that finishes them. In the basket, **Color** and **Species** narrow the list, and only what is listed or selected is sold. **Keep** holds back variants, rare fish or giants and is remembered. Pond weather follows its own schedule, independent of your city. The pond is calm about a third of the time. When new weather starts, a pet names it and sparkles spread around that pet once.

The box icon in the top-right corner of Settings backs up your data or restores it. **Back up** saves notes, imported pets, the fish book, reminders, the playlist, screen time and settings to one zip in `Documents\TinyWorld`. **Restore** replaces the current data with such a file and opens the app again; the data from before stays in the `before-restore` folder next to the log file.

The running version appears under the Settings title. **Open log folder** opens the directory containing `tinyworld.log`.

## Focus sessions

The stopwatch button beside a pet starts a session at once, and ends it when one runs. **Focus** in the tray menu opens **Settings > Focus**, where the times are set. Pick focus, break or rounds and turn the ring: drag it to move in steps, or use the mouse wheel, the arrow keys or digits for any number. The line above **Start** tells when you will be done. The stopwatch button and `/focus` in Tasks start with the same times.

While you work, a small clock counts down at the end of the ground with a pet beside it, and all pets stay quiet; your own `/remind` reminders still ring. That pet does not go fishing or to the music corner before the break, but another one can. When the time is up the pet tells you to rest and wanders off, and it comes back by itself for the next round.

Every finished round brings a decoration, which goes up at once: a lamp, something for the desk or a toy on top of the clock, or something bigger beside it. There are 28, each in three colors. Click one in **Settings > Focus** to put it up or away. A round that is stopped early, or during which the computer sleeps, brings nothing.

The clock stands at the right end of the ground, or at the other end when the music corner or the pond is there, so you can work with music on. It lets the mouse through and fades under the cursor like the other corners. Point at it for its buttons: ✕ stops the session and, during a break, ⏭ goes on with the next round.

## Computer load and AI limits

**Computer load** in the tray menu shows a small strip with the CPU, memory, graphics card, frames per second and what is left of the plans of Claude Code, Codex and Antigravity. For each tool it shows the limit of 5 hours, or that of the week when the plan has no other, and the time until it is back once one is used up. It stands in the free room of the taskbar, so it covers nothing, and leaves out numbers of the computer when there is little room. Rest the pointer on it for a moment and a card opens with the details: every graphics card with its memory and temperature, the network, and each limit with the time until it starts again. Drag the strip along the taskbar, or up onto the screen; the card stays closed meanwhile. The icons of the card read the limits again, open the settings and close the card. The tray menu also turns the strip off.

**Settings > Pets** chooses what is on the strip and where it stands: on the taskbar or in a corner of the screen. On the screen it is one line or a column with a background of your choice, it can be dragged right away, and a plain click still reaches what lies below. With a taskbar that hides by itself or stands upright, the strip goes to the top right of the screen. It starts disabled and hides with the pets while an app is fullscreen.

- Frames per second are those of the whole screen, not of one app, and close to 0 while nothing moves. Windows tells the temperature of the graphics card but not of the processor.
- The limits need Claude Code, Codex or Antigravity on this computer. TinyWorld asks the installed tool every 5 minutes, without using tokens, and never reads its sign-in. A tool that is signed out has a **Sign in** button, which opens the sign-in of the tool itself in its own window. With an API key there are no limits to show, and the strip says **API**. The tools tell the percentage that is left, not a number of tokens.
- Antigravity is read through its command line tool `agy`, version 1.5.28 or later, which comes with the editor or its own installer. Every limit of your plan is shown: a week, and with a larger plan also five hours. With several groups of models the card lists each group, and the strip shows the least that is left for the Gemini models.

## News from Claude Code and Codex

**Settings > Pets > Claude Code, Codex and Antigravity** has two switches, both off at first. The first is for Claude Code and Codex, the second for all three. Each is locked while none of its tools is on the computer.

- **Tell me when they are done or wait for me**: a pet hops up and says which tool is done, waits for your permission, has a question or stopped with an error, and in which folder. Click the pet to bring that window to the front. Nothing is said while you look at that window, nor in Quiet mode; during a focus session the pet does tell. The bubble goes away once you open or close the window yourself.
- **Tell me when a limit is almost used up**: once when 10% or less of a limit is left, and once when it starts again. The strip with the load of the computer need not be on.

The first switch adds hooks to `~/.claude/settings.json` and `~/.codex/hooks.json`; everything else in them stays as it is, down to the spaces. Turning it off or uninstalling TinyWorld removes them; turn it off before you delete a portable copy. Claude Code has to be version 2.1.139 or later, or the switch stays off and says so. The hook runs a short process of TinyWorld that passes on the kind of news, the name of the folder and the window, not what you or the tool wrote. Codex runs a new hook only after you allow it once: open Codex and type `/hooks`.

## Files

Drag a file, several files or a folder from Explorer near a pet. Boxes as tall as the pet come up from the ground beside it, one for each job that suits the files. Drop the files in a box, or anywhere near for the closest one, and it closes and sinks; a small card in the free room of the taskbar shows how far the job is and then the new file. Click the card to see the file in its folder. With no room on the taskbar the card stands on the ground beside the pet. When you drag on without dropping, the boxes go down again.

Drop the files on the pet itself, or in **More** when there are too many jobs for boxes, for a list with all of them:

| Files           | Jobs                                                                                                      |
| --------------- | --------------------------------------------------------------------------------------------------------- |
| Pictures        | Cut out the subject, shrink, stamp, rotate, change between JPG and PNG, save the words in it as text, ZIP |
| Videos          | Shrink, trim, get the sound as MP3, ZIP                                                                   |
| Sounds          | Turn into MP3, ZIP                                                                                        |
| PDFs            | Join into one file, ZIP                                                                                   |
| ZIP and 7z      | Unpack, ZIP                                                                                               |
| Folders         | Sort the files into folders by kind, after you have seen the plan; ZIP, 7z                                |
| Everything else | ZIP, 7z                                                                                                   |

- The new file goes next to the original, which always stays as it is. Only **Tidy up** moves files: drop the same folder again and pick **Undo** to put them back.
- **Tidy up** leaves subfolders, hidden files and kinds it does not know alone, and does not touch projects with all folders in them, the folder of a program or those of Windows. Files that are the same as another one go to **Duplicates**; nothing is deleted.
- **Shrink** on a video lists how small it can get, with about how large and how sharp each one will be: keep it sharp, balanced, smallest, or below the limit of Discord or an email. **Choose a size** has a line to drag on for any other limit, such as 25 or 100 MB; the handle catches on common ones. It is there for one video at a time.
- **Trim** shows the pictures of the video with a handle at each end. Drag the handles, then press **Trim**.
- **Settings > Pets > Files for a pet** turns the boxes off and holds the words for **Stamp**, such as your name.
- The pets deal with one drop at a time. The ✕ on the card stops it; among several files those that are done already stay.
- Pictures with several pages or that move are only packed or read, since a JPG or PNG would lose all but the first.
- **Rotate** shows the picture with a button for each direction. Turn it until it stands right, then press **Save a copy**.
- **Read text** knows Vietnamese and the languages Windows has a pack for. Paper and screenshots come out best. Signs in photos work too, also when they are tilted, but fancy or narrow letters can come out wrong. Look over code, commands and passwords before you use them: a single wrong sign is easy to miss.
- **Join** also takes PDFs that anyone can open but that are locked against changes. One that asks for a password to open stays closed. Fields to fill in stay; bookmarks are left out.
- **Cut out** works best on photos with a clear subject. When several separate things stand out of a single picture, the pet shows them: click those you do not need, then press **Save a copy**. A click elsewhere, or half a minute without one, saves what is left; **Cancel** saves nothing. A picture with more than 16 megapixels comes out at that size.
- A picture or an MP4 video whose download broke off is told about and left alone.
- **Unpack** makes a folder beside the ZIP or 7z file and keeps the file. When everything in it is in one folder already, that folder is used as it is. One with a password asks for it beside the pet: press Enter or **Open**, or **Skip** to leave it closed. When several files are dropped together, the pet asks about one after the other by name. A password that is right is also tried on the rest, and **Skip** only leaves out the file it asks about. If the field says so, click it before you type. One that wants to write outside of its folder or would fill the drive is refused.
- **Pack and lock** is there for everything but ZIP and 7z files: it makes a 7z with a password of yours (AES-256), which hides the names of the files too. The eye shows what you type. A lost password cannot be found again, and the app does not keep it.
- **7z** gets documents, source code and programs smaller than ZIP but takes longer. Windows 10 does not open such a file by itself: whoever gets it needs 7-Zip or a pet. Pictures, videos and the like are packed already, so they only get ZIP.
- **ZIP** and **7z** leave out links to other folders inside a folder.
- Files dragged out of an archive have to be saved to a folder first.
- HEIC and AVIF pictures need the codecs of Windows for them, which many computers have already; others are in the Microsoft Store.
- Everything happens on this computer; no file is uploaded.

## Chat and tasks

Right-click a pet, or press **Alt + Space** in any app to open **Tasks**; press it again to close. To use other keys, click the shortcut under **Settings > Pets** and press them. The shortcut rests while a fullscreen app hides the pets. **Tasks** is enabled by default. Type the name of an app or website and press Enter: the first match is already selected and the arrow keys pick another. Tab finishes the name you are typing: `/y` becomes `/yt`, `we` becomes `web`. Any other text is searched on Google; the row below opens the first YouTube video for it instead. Plain requests such as "turn the volume up" work too, and `/` lists every command. A calculation shows its result at once and Enter copies it: `15% * 230`, `(3 + 4) x 2`, `200 + 10%`, or units as in `5 inch cm`, `70 kg lb` and `37.5 c f`. `1.250` is 1250 in Vietnamese and 1.25 in English, unless another number of the sum tells. Digits that are more often a year, a date or a telephone number, such as `2025-2026` or `30/4`, show the result below the searches; with spaces or an `=` at the end it comes first. An empty box shows your five most recent tasks, with a button to clear them all. The window closes once the task is done and stays open when the pet has a question, a reminder list or a screenshot to show.

The clock button beside the pet, or `/remind`, opens a time picker: roll the hour and minute with the mouse wheel, drag them or type the digits, say what to be reminded of and check the line that tells when it rings. Pick days to make it ring every week on them. Typing works too: `/remind 17:30 meeting`, `/remind 15m drink water` or `/remind 9:00 Mon-Fri standup`; `/remind 17:00 Friday report` rings on the next Friday only. `8 pm`, `tomorrow 9:00`, `every evening 8:00`, `every day except Sunday`, `Monday next week` and `this weekend` (once on each day) are understood too. If the app was closed at the time of a repeating reminder, the pet still says it later that day. When a time reads two ways, such as `17h30`, the pet asks whether you mean 17:30 or 17 hours 30 minutes from now.

The camera button beside the pet takes a screenshot without opening the window.

**Chat** starts disabled. Enable **Settings > Pets > Chat with pets** to ask a question online. The two tabs can be enabled independently. When both are available, select the one you want at the top of the window.

The pet waits while the window is open. Chat sends your question with recent conversation context to Google. You can copy an answer, follow a link or open the source of an image. Suggested questions change daily. Wait at least three seconds between messages. If a request is limited, the window tells you when to retry. Closing the window ends the conversation.

## Gestures and windows

Interacting with the pets:

| Action                                                 | Pet                                                                                                                                                                                                                                                                                           |
| ------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Leave it alone                                         | Stands, walks and runs on its own; turns around at the screen edge. With a single pet, an edge that borders another screen sometimes leads it over there; with 2 or more, the group stays on one screen. Pets walk through each other                                                         |
| A window nearby                                        | Climbs the side of the window up to its top edge (for a floating window it jumps up to grab the side, then climbs; it gives up if the bottom is more than about 270 px above where it stands), walks along it, perches on the edge, jumps to another window, or jumps or climbs down          |
| Drag another window right up to a pet                  | The pet runs away the other way; on a window with nowhere left to go it gets down, and on the ground when cornered against the screen edge it jumps in fright. Maximizing or resizing a window doesn't count                                                                                  |
| Close a window nearby (within about 400 px)            | The pet turns toward it and hops twice to celebrate (not every time; at most once every 15 seconds)                                                                                                                                                                                           |
| Drag the window a pet is standing on                   | The pet rides along; drag it up against the top of the screen and there's no room left to stand, so the pet falls                                                                                                                                                                             |
| Minimize or close that window                          | The pet falls onto the window below or the taskbar                                                                                                                                                                                                                                            |
| Another window covers it                               | The part of the pet under that window is hidden (clicks there go to the window), and after a while it walks out to where it isn't covered. When it's fully covered (e.g. you click a maximized window underneath) it drops in front of every window right away, letting go if it was climbing |
| Cursor nearby                                          | When standing still, it turns toward the cursor                                                                                                                                                                                                                                               |
| Click                                                  | Hops once, then keeps walking or running; wakes up if asleep; lets go if climbing. Rapid clicks only make it hop once                                                                                                                                                                         |
| Pick it up and drop it                                 | Falls to the edge of the window below or the taskbar and bounces a little on landing; dropped from high up it gets dizzy: wobbling, with stars circling its head                                                                                                                              |
| Drag, fling the mouse and let go                       | Gets thrown with momentum and bounces off walls; thrown toward another screen it flies over there                                                                                                                                                                                             |
| Drag a pet to another screen                           | The pet follows the cursor onto that screen                                                                                                                                                                                                                                                   |
| With several pets, throw or drag one to another screen | The others run after it, coming in from the edge facing the old screen: the closest to that edge first, the farthest last; sleeping ones lie down right by that edge                                                                                                                          |
| Click where two pets overlap                           | The one on top gets the click; the one just clicked or dragged goes on top of the others                                                                                                                                                                                                      |
| Double-click                                           | That pet says the time, weekday, date, lunar date and the weather in the chosen city ("No internet" when offline)                                                                                                                                                                             |
| Right-click                                            | Open the enabled Chat or Tasks tabs beside the pet.                                                                                                                                                                                                                                           |
| Two pets meet                                          | They stop and face each other, sometimes say hello or walk together for a while; at bedtime they sleep side by side                                                                                                                                                                           |
| No pet touched for 3 minutes                           | The whole group comes down to the taskbar (jumping or climbing down from windows) and falls asleep one by one: clicking or dragging any pet counts for the whole group. Clicking anywhere on the screen or dragging a pet wakes everyone up                                                   |
| Hold **Ctrl** while clicking                           | The click goes through the pet to the app underneath                                                                                                                                                                                                                                          |

If you change the resolution, DPI scale, taskbar position or size, or plug in or unplug a monitor while the
app is running, the overlay readjusts within about a second: pets stand on the new ground, a pet standing
on a window stays on that window's edge, and if the monitor a pet is on gets unplugged, the pet moves to
the main screen. With an auto-hiding taskbar, pets stand on top of it when it slides up and drop to the
bottom of the screen when it slides away. Pets, notes and windows follow the display scaling of Windows.

Clicking a pet doesn't take focus away from the app you're using. When an app goes fullscreen (videos,
games, presentations: a window covering the entire screen, not counting maximized windows), the pets hide
and come back when fullscreen ends. While hidden (including when hidden from the tray) the app stops its
loop entirely, and the pets wait where they were until they reappear.

Notes and tasks pinned to the screen have an eye beside the ✕. Press it when a sheet stands in the way: it then fades
under the cursor like the corners, and clicks and the wheel go to the window behind it. Only the eye still takes the
mouse: press it again to use or drag the sheet.

**Settings > Pets > Hide from viewers** (off by default) keeps the pets, pinned notes and the strip with the computer
load out of screen sharing, recordings and screenshots, while you still see them. Your own screenshots lose them too.
It needs Windows 10 version 2004 or later.

## World and health

Things that happen without you doing anything (each can be turned off in the **World** tab):

- At night (from sunset in the chosen city, or 19:00–6:00 without a city) pets walk slower and get sleepy
  sooner
- Weather only around the pets, fitted to each one's shape: sunny (sunbeams, sparkles; falling petals in
  spring), clear night (stars, the odd shooting star), cloudy (clouds drifting overhead), rain (drops
  splashing on the ground), snow, fog, thunder (flashes, pets get startled). From 33°C heat haze rises on
  both sides of a pet; at 15°C and below pets breathe out puffs of mist (puffing harder when walking or
  running). Without a city the weather is simulated by season, with no temperature; with a city but no
  internet, one pet says "No internet" and there are no effects
- Temperature label next to the pets (needs a city): a weather icon and °C, standing behind one pet. When
  the weather changes, the pet's line includes the temperature, e.g. "It's raining, 24°C"
- Chit-chat (greeting each other, grumbling about the rain): one line every 15 minutes for the whole group
- Music corner: click the note button beside a pet while music is playing and it goes to sit in a small room at the
  end of the ground. The room lets the mouse through; only its ♪ and ✕ buttons take clicks (✕ appears when you
  point at the room). ♪ opens the panel with the
  song, volume and playlist, plus buttons to change the furniture and to close the corner. ✕, or the note button beside
  a pet again, leaves the corner while the music goes on. The panel follows the app you can hear. When the music comes
  from another tab than the one Windows controls, only its volume can be changed. The World tab can also let
  the corner open by itself after about 20 seconds of music, or turn it off. It closes after a minute of silence
- Event calendar: on the day (Tết, Mid-Autumn, Christmas... or events you add, on the solar or lunar
  calendar) one pet says that occasion's line once a day. The World tab shows today's events
- From 2:00 to 2:30 a.m., if you're at the computer (a key press or mouse input within the last minute), a
  ghost flies around the screen once a night; it swoops down to each pet's height, and any pet it flies
  past jumps in fright, waking up even if asleep

**Health** tab (all off by default, the data stays on this computer):

- Screen time: counted while you touch the mouse or keyboard, and for up to an hour without touching them while
  a video or a call keeps the screen on. Locking the computer for 2 minutes or 5 minutes away is a break.
  Shows today, the current stretch, the longest stretch, how many breaks you took and the last 7 days. Can
  be cleared
- After 50 minutes in a row (adjustable) a pet hops up to remind you to rest your eyes; every 60 minutes
  at the computer (adjustable) it reminds you to drink water. Click the pet that's reminding you to dismiss it
- At bedtime (23:00 by default) a pet says so once and they all go to sleep, after finishing their fishing or
  music. For 2 hours, or until you come back from a break, clicks elsewhere don't wake them; clicking a pet does
- Press Ctrl+S 5 times in 10 seconds and a pet complains "It's already saved"
- While you're typing (input while the mouse stands still), pets don't chit-chat
