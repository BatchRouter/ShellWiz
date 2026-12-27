# Test box

Runs the desktop on a private screen, clicks through a case and saves pictures. It uses made-up devices and services, an empty home folder and no network, so it cannot change the computer.

```sh
cargo build
tests/box/run.sh sound
```

The pictures and logs are in `target/box/<case>`. The output lists every call that would have changed the system. Give each run its own display number to run several at once: `tests/box/run.sh network 42`.

You need `bwrap`, `Xwayland`, `muffin`, `xprop`, `xrandr`, `xwininfo`, Python with Pillow and the D-Bus module, and [labwc](https://labwc.github.io/) as an invisible screen. If labwc is not installed, set `LABWC_ROOT` to a folder with its unpacked package.

| Variable | Meaning |
| --- | --- |
| `SHELLWIZ` | The program to test. Default: `target/debug/shellwiz` |
| `LIMIT` | Seconds until the run is stopped. Default: 90 |
| `BOX_OUT` | Folder for the results |
| `SIZE` | Size of the screen. Default: `1440x900` |
| `LOOK` | `light`, `contrast` or both, to see a case in these colors |

A graphics card is not needed. Without one, the processor draws everything, which is how GitHub's computers run it. `WLR_RENDERER=pixman` does the same on a computer that has one.

## On every change

`tests/box/screens.sh` runs in the job "Screens" of the CI. It compares nothing with stored pictures, because fonts and drawing differ between computers.

| Check | What fails it |
| --- | --- |
| Bars | A window of ours or of a made-up app with another bar height, bar color or button places than Settings |
| Settings pages | A page that does not open, has no title or is empty, in the dark or the light look, or a panic in the log |
| Panels | Start, quick settings, the calendar or the notifications do not open or close, or the taskbar has other pixels afterwards |
| Motion | Something still moves when nobody touches anything |

The job keeps the pictures for three days. `pages.png` shows every page at once. Run it here with `tests/box/screens.sh 41`, which uses two display numbers.

## Files

| File | What it does |
| --- | --- |
| `pages/case_<name>.sh` | The clicks. `search <page id>` opens a page, `at X Y` clicks in the settings window and `shot N` saves a picture |
| `pages/before_<name>.sh` | Optional. Prepares files or services before the desktop starts |
| `pages/mock_<name>.py` | Made-up system services on a private bus. `log()` records each call |
| `pages/bin*` | Made-up commands. They write what they were asked to `$CALLS` |
| `pages/raw_<name>.sh` | A case that starts everything itself, such as `headers`, `start`, `search`, `panels` and `windows`. `desktop` starts the program and waits until it is drawn |
| `help.sh` | Makes the pictures of `docs/help` anew, from `pages/raw_help.sh` and `pages/raw_help_session.sh` with `pages/help_shared.sh`. Build the program and the window manager first. Takes a display number: `tests/box/help.sh 42` |
| `pages/case_design.sh` | The pictures of `docs/design.md`: a page, and a question inside a page. Run it once more with `LOOK=light` |
| `pages/raw_crash.sh` | Kills the taskbar, the desktop and the taskbar with Settings open, and prints how long each takes to be back and what the pretend Cinnamon was asked to do with its panels. `pages/keeper.sh` and `pages/mock_panel.py` are shared with the next one |
| `pages/raw_crash_loop.sh` | A taskbar that always crashes: safe mode, then the end. Then the way out of a session of our own. Run with `LIMIT=90` |
| `pages/raw_crash_session.sh` | The same in our own window manager. The apps of the sign-in must not start twice |
| `pages/raw_trial.sh` | A trial that ends by hand, by itself and with its terminal. Compares every file and the theme of other apps before and after. Run with `LIMIT=260`; `TRY=60` is its length in seconds, which only a development build accepts |
| `pages/raw_session_end.sh` | What services are told about the colors of GTK and Qt apps at the start and at the end of our own session, with `OK` or `WRONG` |
| `pages/raw_qt_colors.sh` | A GTK, a Qt 5 and a Qt 6 window side by side, dark and light, with `OK` or `WRONG` for colors and bar height. Needs unpacked PyQt packages in `target/qt-root`. Run with `LIMIT=100` |
| `pages/case_log.sh` | The Problems page with a made-up log, and the copied text |
| `pages/raw_drag.sh` | Drags a pinned app, lets go, starts again, and gives a drag up |
| `pages/raw_results.sh` | Search results while a letter is typed, with and without animations, and the options of the taskbar |
| `pages/raw_window_corners.sh` | Corners and line of a terminal, a GTK app and Settings in our own session, in four looks. Needs `window-manager` built. Run with `LIMIT=80`, and with `SIZE=1920x1440` for a screen at 150 % |
| `pages/raw_window_motion.sh` | Films windows of our own window manager that close, and the way between two workspaces |
| `pages/raw_night.sh` | Night light on the page Display and on its tile in our own session. Needs `window-manager` built |
| `pages/raw_typing.sh` | Types with a Swedish and an American layout in our own window manager |
| `pages/raw_page_motion.sh` | Films settings pages that slide in, also several in a row and without animations |
| `pages/case_sources.sh` | App sources with made-up sources: off, undo, faster servers, adding with a key and an error, removing and a refused password |
| `pages/case_schedule.sh` | Changes how often snapshots are saved |
| `pages/case_cleanup.sh` | Clean up with 100,000 made-up files: the look, a list, the question, the bar and bringing back. It stops unless the home folder is the made-up one. Run with `SIZE=1920x1440 LIMIT=200` |
| `pages/case_restore.sh` | Goes back to a made-up snapshot: too little battery, a refused password and a failed run. Run with `LIMIT=80` |
| `pages/case_keep.sh` | Turns Wi-Fi off and swaps the mouse buttons, and lets the old values come back, also with Settings closed |
| `pages/raw_keys.sh` | Presses volume, brightness and other special keys and shortcuts in our own session, also while the screen is locked. Needs `wiz-lock` in `target/loginwiz/target/debug` |
| `pages/raw_habits.sh` | Follows the settings for windows in our own session: clicks on a header, dragging with a key held, the window under the pointer, snapping, and where new windows open |
| `pages/raw_edges*.sh` | The taskbar on every edge, full width and floating, with its panels and large windows, hidden at a side, and in our own session. They print `WRONG` when the room that is kept is not right |
| `pages/raw_alerts_*.sh` | Pop-ups that slide, stack and are swiped away, the signs for drives and things in use, and the calendar with week numbers and cities |
| `pages/raw_shots_x11.sh` | Takes, draws on, saves, copies and keeps screenshots on X11, and picks a color |
| `pages/raw_shots_words.sh` | Reads a dark and a light letter in Swedish and English, installs the reader from a pretend package service first, and copies, joins and changes the words. Needs Tesseract with both languages in `LABWC_ROOT`. Run with `LIMIT=120` |
| `pages/raw_shots_page.sh` | Screenshots of a whole page: a window, a part of it, the window in use and one that is ended with the mouse. Compares every row with the page. Run with `LIMIT=170` |
| `pages/raw_shots_page_session.sh` | The same in our own session, with a Wayland window. Run with `LIMIT=100` |
| `pages/raw_shots_session.sh` | The same with the Print keys in our own session, and nothing while the screen is locked. Needs `wiz-lock` in `target/loginwiz/target/debug` |
| `pages/raw_record.sh` | Recording on X11: a screen, an area and a window that moves, sound from test tones, the sign, the countdown, missing parts, and what ends it: lock, sleep, another screen size, a closed window and a killed taskbar, two taskbars and one at a side. Run with `LIMIT=520` |
| `pages/raw_record_session.sh` | The same in our own window manager, with Super+Shift+R. Run with `LIMIT=150` |
| `pages/clipboard.py` | Writes what is on the clipboard into a file |
| `pages/copy.py` | Holds text, a picture or other types on the clipboard, like another program |
| `pages/raw_clips.sh` | Clipboard history: turned on, copies, filter, keyboard, pins across a restart, and what is never kept. Run with `LIMIT=150` |
| `pages/raw_clips_session.sh` | The same in our own window manager: copies from Wayland and X11 apps, passwords, pasting a chosen one into both, Super+V, and that other programs are not shown the clipboard. Run with `LIMIT=150` |
| `pages/raw_emoji.sh` | Emoji and symbols on X11: search, typing into a GTK field and reading it back, skin tones, used last and the keys. Run with `LIMIT=120` |
| `pages/raw_emoji_looks.sh` | The same panel as it opens, also with animations off. Run also with `LOOK=light`, and with `LOOK=plain` for a system without a color font |
| `pages/raw_emoji_session.sh` | Typed into a Wayland app and copied for an X11 app in our own window manager. Run with `LIMIT=120` |
| `pages/raw_codes.sh` | Short codes on X11: a GTK window with a password field, a terminal, a lock screen, a program that holds the keyboard, and the cost of an idle minute. Run with `LIMIT=240` |
| `pages/raw_codes_session.sh` | The same codes in Wayland fields and a terminal in our own window manager. Run with `LIMIT=150` |
| `pages/case_codes_card.sh` | The card for short codes. Run with `SIZE=1920x1440`, and once with `LOOK=light` |
| `pages/entry_app.py` | A GTK text field that writes what is in it into a file |
| `pages/clip_app.py` | A GTK app that copies or pastes on a key press, for Wayland or X11 |
| `pages/globals.py` | Prints what a Wayland program from outside is offered |
| `pages/raw_desk_displays.sh` | Icons and a widget on two displays made with RandR: drags to the second one, takes it away, puts it back and makes it smaller. Prints `OK` or `WRONG` for the saved places. Run with `SIZE=1920x1080` |
| `pages/raw_icons_*.sh` | The desktop icons: size, order and stacks, the Trash, easing after a drop, and dragging into other apps |
| `pages/raw_video.sh` | A video behind the icons on X11: when it moves, when it stands still, a broken and a missing file, and what it costs. Run with `SIZE=1920x1080 LIMIT=330` |
| `pages/raw_video_session.sh` | The same in our own window manager, also while the screen is dark. Run with `LIMIT=150` |
| `pages/raw_widgets_new.sh` | The player, tasks, photos and weather widgets in their three sizes, adding and removing tasks, and a player that stops and starts |
| `pages/raw_widgets_weather.sh` | The question before the weather, choosing a city and no network. A made-up `curl` answers. Run with `LIMIT=100` |
| `pages/raw_widgets_weather_old.sh` | Weather from hours ago, the edit mode, Fahrenheit and the switch on the Privacy page. Run with `LIMIT=100` |
| `pages/raw_widgets_photos.sh` | The photo widget with no, an empty and a missing folder, the fade with and without animations, and opening a picture |
| `pages/raw_pictures.sh` | Our own pictures: the card and a click on it, three as the desktop, two displays of different size, and light by day while it changes, with and without animations. Run with `LIMIT=150`, and with `LOOK=light` for the card in the light look |
| `pages/raw_window_sets.sh` | Saves two open windows as a set, moves one and closes the other, and opens the set again. Then an app that always opens in its own place, going from one header menu to the next, and a question over the window that asks it |
| `pages/raw_window_sets_x11.sh` | The same sets and rules on a desktop with a window manager of its own |
| `pages/raw_corners*.sh` | The corners of the screen on X11 and in our own session: a rest, a quick visit, a held button and a full-screen app. They print `WRONG` when a corner starts something it should not. Run with `LIMIT=150` |
| `pages/raw_previews_x11.sh` | Live pictures of windows on X11, in the overview and over the taskbar, also of a minimized one, and what they cost. They have to change with the window. Run with `LIMIT=150` |
| `pages/raw_pointer.sh` | Our own mouse pointer: chosen, read as apps read it, in another accent, and the one from before given back. Prints `OK` or `WRONG`. Run with `LIMIT=120` |
| `pages/raw_sounds.sh` | Our own sounds: heard before the choice, chosen, played for notifications, and the ones from before given back. A stand-in writes down what would be played. Run with `LIMIT=60` |
| `pages/raw_peek.sh` | Rests on previews in our own session and films the other windows fading, also for a minimized window and without animations |
| `pages/raw_displays.sh` | A taskbar on each of two displays made with RandR, the windows each one shows, and a display that goes and comes back. Run with `SIZE=1920x1080` |
| `pages/raw_find_files.sh` | Search with a made-up `srw`: the row that offers an index, turning it down, and what a click lists and starts |
| `pages/raw_find_text.sh` | The text inside made-up text, Word and PDF files, and that closing the panel ends the search. Needs `gwz` and `pdftotext`. Run with `LIMIT=150` |
| `pages/raw_find_speed.sh` | Time from a key to the name with a million names in the index. Prints numbers. Needs `srw`. Run with `LIMIT=170` |
| `pages/raw_old_tray.sh` | Tray icons of older apps on X11: a GTK 3 icon and a bare X11 window that show, hear clicks, open their menu and leave |
| `pages/raw_old_tray_session.sh` | The same icons in our own session, where the menu has to open at the pointer |
| `pages/raw_own_bars.sh` | Gives a real Firefox the title bar of other windows, its own and the usual one again, and the same in made-up settings of Chrome and an editor. Run with `LIMIT=170` |
| `pages/raw_viewer.sh` | The viewer for pictures and PDF, with a file name that is no text, without a file and with a missing one |
| `pages/raw_smooth.sh` | Opens and closes Start three times and says how many pictures came late while it moved. Then nothing may move any more. Run with `LIMIT=90` |
| `pages/raw_access.sh` | Reads the desktop, the taskbar, the panels and every page of Settings as a screen reader does, into one `.tree` file each. `to_fix.txt` lists controls without a name or a state. Run with `LIMIT=600` |
| `pages/raw_access_session.sh` | The same for the switcher and the window menu, which only our own window manager has, and for Settings closed and opened again. Run with `LIMIT=150` |
| `pages/raw_keyboard.sh` | Keys only: Tab and Shift+Tab through the taskbar, panels, Start and the desktop, the arrows, Shift+F10, the menu key, Ctrl+arrows and Escape. `keys.txt` says `OK` or `NOT OK`, and a `.walk` file lists what had the keyboard. Run with `LIMIT=580`, and once with `LOOK=contrast` |
| `pages/raw_keyboard_pages.sh` | Every settings page with Tab and Shift+Tab, with the same files. `PART=2/8` does the second of eight parts. Run with `LIMIT=1100` |
| `pages/raw_desktop_keys_session.sh` | Super+Shift+B, the menu key and Escape on the desktop of our own session |
| `pages/a11y.sh` | Starts the accessibility bus of the box. Source it before the program |
| `access.py` | Reads the accessibility tree and checks it. It only works inside the box |
| `pages/raw_all_texts.sh` | Every settings page, the panels, Start and the desktop with large text. The program writes down each text that ends in "…", is wider than its place or lies on another one. `LOOK="Largest 150"` is the text size and the scale. Run with `SIZE=1920x1440 LIMIT=420` |
| `pages/raw_sharp.sh` | The desktop, Start, the notifications, a menu, a dragged icon and Settings at 100, 125, 150 and 200 %, and two displays at 150 %. Run with `SIZE=1920x1080 LIMIT=200` |
| `pages/raw_idle.sh` | Processor time and wake-ups of the taskbar and the desktop while nobody touches anything. Prints numbers. Run with `LIMIT=70` |
| `pages/raw_busy.sh` | The battery view with a made-up app that keeps the processor busy, and after it has ended |
| `pages/case_themes.sh` | Light, light by day, high contrast, an own color by strip and by typing, and the color from a made-up desktop picture. Prints what the other Wiz apps read |
| `pages/raw_online.sh` | Online accounts with a made-up service: turning a use off, one that is refused, a removal that is cancelled, signing in and removing. Run with `SIZE=1920x1440 LIMIT=110` |
| `pages/raw_choose.sh` | Other apps open and save through the real desktop portal, with our window: the switch on and off, two apps at once, a taskbar that ends, `zenity`, a drawing app, a text editor and Firefox. Run with `LIMIT=480` |
| `pages/choose_ask.py` | Asks the portal for a file window as another app does and prints the answer |
| `pages/raw_old_links.sh` | What our own session puts in front of `PATH`, then links to old settings programs, and searching for the old windows. Run with `LIMIT=110` |
| `pages/case_saved_looks.sh` | Saves two looks, goes from one to the other and back, renames, removes, sends one as a file and loads it, also a broken one. Run with `LIMIT=110` |
| `pages/raw_depth.sh` | Start, the notifications and quick settings with a colorful, a white and a black desktop picture, in the dark and the light look, and with see-through panels turned off. Run with `LIMIT=170` |
| `pages/raw_looks.sh` | Every widget, Start, search, all panels and the menus in one look. Run with `LOOK=light`, `LOOK=contrast` or both |
| `pages/case_pages_more.sh` | Pictures of the second half of the settings pages. `case_pages.sh` has the first |
| `pages/case_passwords.sh` | Saved passwords in a real keyring of the box with made-up entries: a wrong password, showing, searching and removing |
| `pages/case_scanners.sh` | The real `scanimage` with its pretend device: looking first, the frame, cancel, a PDF of two pages, the paper feeder and another folder. Run with `SIZE=1920x1440 LIMIT=230` |
| `pages/case_fingerprints.sh` | Fingerprints with a made-up reader: password, adding, testing, removing and leaving the page in the middle. Run with `SIZE=1920x1440 LIMIT=120` |
| `pages/raw_uninstall.sh` | Uninstalling a made-up app from search, up to the question and its answer, and Ctrl+Shift+Esc |
| `pages/raw_task_key_session.sh` | Ctrl+Shift+Esc in our own window manager |
| `screens.sh`, `screens.py` | The checks of every change, described above |
| `pages/raw_ci_*.sh` | The three cases of `screens.sh`: bars, settings pages and panels |
| `compare.sh` | Runs cases with an old and a new program and fails when a picture differs |
| `compare.py` | Compares two pictures, two folders, or areas of one picture |
| `ignore.txt` | Areas that may differ, such as the clock |
| `xt.py` | Moves the pointer, clicks, types, waits until the screen is still and saves it |
| `sheet.py` | Puts pictures side by side: `sheet.py out.png one.png two.png` |
| `film.py` | Films a part of the screen, for movements. `more` and `bar_motion` use it |
| `windows.py` | Opens small windows of made-up apps |

`scale` changes the screen between 100, 200 and 300% and fails with "THE BAR IS NOT IN ITS PLACE". Run it with `SIZE=1920x1080`.

`panel_motion` films panels and previews as they open, change and close, with and without animations.

`start_time` prints the time from the Super key until Start is first seen, and fails when our own part of it takes more than 50 ms. Use a finished build for it (`SHELLWIZ=<path>`).

`headers` fails with "WRONG HEIGHT" or "THE BARS DIFFER" when the bar of another app is not the same as ours. For everything else, compare with the version before, or look at the pictures.

Run two cases at a time on a small computer. A busy one needs a larger `LIMIT`.
