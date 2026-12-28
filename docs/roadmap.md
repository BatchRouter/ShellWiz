# What we want to build

This is the full list for a complete desktop on Linux, Windows and macOS from one codebase. Every item has a number, so it can be given to a person or an agent and checked off.

"Done when" is the test. An item without that proof is not done.

The wave says when it can start. Wave 0 comes first, because everything after it builds on those parts. Items in the same wave can run side by side.

| Wave | What it brings |
| --- | --- |
| 0 | Shared parts: smaller files, one motion kit, one options file, tests in a sealed box |
| 1 | The same header in every app of ours, and motion everywhere |
| 2 | A complete taskbar, Start, panels and desktop |
| 3 | Settings that replace every old system window |
| 4 | Our own window manager, lock screen and sign-in |
| 5 | Everyday tools, and the same features on Windows and macOS |
| 6 | Speed, accessibility, languages and releases |

## Progress

| No. | State |
| --- | --- |
| F-01 | Partly. The shared and Linux files are split. Ten files that only Windows uses are still over 700 lines |
| F-02 | Done. A page is one file and one place in the list in `src/pages.rs` |
| F-03 | Done. An option is one line in `src/model/options.rs`. One unknown value no longer resets the others |
| F-04 | Done. The gallery in `wiz-ui` shows every movement |
| F-05 | Done. `tests/box/run.sh` |
| F-06 | Done. `tests/box/compare.sh` |
| F-07 | Done. Shortcuts, the command line, search, the corners of the screen and, in our own session, swipes on the touchpad use the list in `src/commands.rs`. The case `corners` shows it. Nobody has tried the swipes with a real touchpad, and the corners on Windows are only built |
| H-01 | Done. Checked on Linux. Nobody has looked at it on a real Windows or macOS screen |
| H-02 | Done. Every Wiz app has the same bar |
| H-03 | Done |
| H-04 | Done in our own window manager |
| H-05 | Done. Smithay, for the reasons in [linux.md](linux.md#wayland-and-our-own-window-manager) |
| H-06 | Works in the test box and on a small virtual computer. Not yet used as a real session |
| H-07 | Done on Linux for five browsers and three editors. Tried in the test box with a real Firefox and with made-up settings of Chrome and Visual Studio Code. Windows and macOS have no such list yet |
| H-10 | Done for the bars of Settings, the file window and three made-up apps on X11: every run of the checks measures them in front of the other windows |
| H-11 | Partly. Colors and bar height match GTK apps in the test box, with Qt 5 and Qt 6.4 without Qt's own GTK part. With that part, as on Mint and Ubuntu, Qt 5 and Qt 6 up to 6.4 keep their own colors. Not tried: Qt 6.5 and newer, a real session, Wayland, KDE apps, GNOME |
| H-12 | Done for every app in our own window manager. On other desktops, Windows and macOS only our own apps have it, and nobody has looked at it on Windows and macOS |
| M-01 | Done on Linux. Start rises, fades in and leaves faster. A finished build has drawn it 9 ms after the key on a laptop, and 25 ms the first time. In the test box it was seen after about 75 ms, because two window managers there draw with the processor. The case `start_time` fails above 50 ms for our own part. Not measured on a real screen, on Windows or on macOS |
| M-02 | Done. The case `panel_motion` films it |
| M-03 | Done |
| M-04 | Done. A settings page comes in from the side it is on in the list. The case `page_motion` films it |
| M-05 | Done for "More options" and the questions on settings pages |
| C-05 | Done on Linux where `ubuntu-drivers` is there. The Updates page shows the driver each device runs with, installs another one and goes back to the one of the system. Not tried on a computer with a graphics card that needs one |
| C-11 | Partly. Add, test and remove are on the Accounts page, tried with a made-up service. Never tried with a real reader. The service open-fprintd cannot remove a single finger, and the page says so |
| C-19 | Done on Linux. Displays in our own window manager, addresses, touchpad, main button and the layout in use come back after 15 seconds. Wi-Fi, airplane mode and the firewall only do so for someone who uses the computer from another one, because anyone else can switch them back. Not tried with real displays or from another computer |
| C-22 | Done on Linux with the pretend device of the scanning library. Not tried with a real scanner or a paper feeder |
| M-06 | Done. The case `bar_motion` films ten apps that open and close |
| M-07 | Done |
| M-08 | Done. Dragging, Escape and the order after a restart are tested in the box |
| M-09 | Done |
| M-10 | Done on Linux with made-up apps. Swiping was tried with the mouse, not with a finger |
| M-11 | Done in the shared library. An app gets it when it moves to the new version, so far this one, KeyWiz and FileWiz |
| M-12 | Done |
| M-13 | Done on Linux. Filmed with and without animations and with 100 icons |
| M-14 | Done in our own window manager, for volume, brightness, the microphone, Caps Lock, Num Lock and the layout. Other desktops show their own bar |
| M-15 | Done in our own window manager, also for apps that end without a word and for old X11 apps. The case `window_motion` films it |
| M-16 | Done in our own window manager. Workspaces slide and follow three or four fingers, and a short swipe goes back. Tested with a made-up touchpad on a small virtual computer |
| M-17 | Partly. The line in the log that counts pictures also says how many came late while something moved, and the case `smooth` fails when anything still moves after Start is closed. Late pictures do not fail it, because the test box draws with the processor. Numbers from built-in graphics are missing |
| T-01 | Done on Linux. Windows keeps its own way of hiding the taskbar |
| T-02 | Done: 40, 48 or 56 high |
| T-03 | Done. Windows of one app share a button always, only when it gets tight, or never |
| T-04 | Done on Linux with made-up apps |
| T-05 | Done. Middle click and the wheel can be changed under Taskbar |
| T-06 | Done on Linux, for the numbers that the desktop does not use itself. In our own window manager the numbers do not show while Super is held |
| T-08 | Done on Linux with X11. Dropping files on the bar under Wayland is not tried |
| T-09 | Done on Linux. Turned off together with recent files |
| T-10 | Done. The date has six ways to be written and one of your own |
| T-11 | Done. Two batteries count as one, as the system reports them. Not tried on a computer with two |
| T-13 | Done on Linux, on X11 where no other tray is there and in our own session. Tried with a GTK 3 icon and a bare X11 window, not yet with a Wine or Java app. The short messages that such an icon can send are not shown |
| T-14 | Done on Linux. Icons begin behind the arrow and can be dragged onto the bar |
| T-15 | Done on Linux with made-up networks for all five states |
| T-16 | Partly. The meters for processor, memory and network work. Nobody has seen the one for graphics on a computer that reports it, and the others cost under 0.2 % of one core in a finished build |
| T-18 | Done on Linux with a made-up player |
| Q-01 | Done. Switches can be added, removed and moved. Tested with made-up services |
| Q-02 | Done on Linux |
| Q-03 | Done on Linux |
| Q-04 | Done on Linux: groups by app, actions and replies also from the list |
| Q-05 | Done on Linux |
| Q-06 | Done on Linux with a made-up calendar service and made-up files. Not tried on a real calendar or online account. Windows and macOS read chosen files, without a reminder, and have not been looked at |
| Q-07 | Done on Linux. Windows counts weeks the ISO way |
| Q-08 | Done on Linux. Batteries, time left, the power mode and the three apps that keep the processor busiest. A battery does not say which app uses it |
| Q-09 | Done on Linux with a made-up disk service. Not tried on real drives |
| Q-10 | Partly. Signs, names and muting work with a made-up sound service. Sharing of the screen cannot be stopped, and nothing was tried on a real one |
| Q-11 | Done on Linux. Sound was tried with a made-up player only, and waking from sleep not at all. An alarm cannot wake the computer. Windows and macOS do not have it |
| S-01 | Done on Linux, in Start and inside Settings. The name of a page also lists its options, and results can be narrowed to settings. On Windows only the options of our own pages are known |
| S-15 | Done. Linux is tested in the box, and Windows with pictures of the built program |
| S-02 | Done. Time zones come from the files on Linux and from Windows itself |
| S-03 | Done. `>` starts a program with its arguments, also in a terminal. Nothing is given to a shell |
| S-04 | Done on Linux. New means the menu file changed in the last seven days, so an updated app can show as New too. Windows and macOS show no list |
| S-05 | Done on Linux. Windows and macOS build the same code and have not been looked at |
| S-06 | Done. Uninstall leads to the question on the Apps page, and to the list of apps on Windows. Opening as administrator is there on Windows, not tried yet. On Linux an app asks for the rights itself |
| S-07 | Partly. Names come from SearchWiz once it has an index, and Start offers to make one. With a million made-up names a finished build had the name on screen 102 ms after the key (median, worst 136, animations off) and 244 ms with animations: the goal of 100 ms is just missed. Two letters take SearchWiz alone about half a second |
| S-12 | Partly. Done on Linux with GrepWiz for plain text, Word, Excel and OpenDocument files, and PDF where `pdftotext` is installed. Windows and macOS do not search inside files yet |
| A-11 | Done on Linux. Ctrl+Shift+Esc opens TaskWiz, or the task manager of the system, unless something else has these keys. Windows keeps them for its own |
| S-08 | Done on Linux. Windows has lock, sleep and mute. Emptying the Trash and ending the session have to be picked |
| S-09 | Done on Linux, with a switch under Privacy. Off on Windows, which has no Privacy page yet |
| S-10 | Done on Linux. Touch was not tried. Windows and macOS have not been looked at |
| S-11 | Done on Linux. On other systems `kill` finds programs with a window and asks those windows to close |
| S-13 | Done on Linux, with the list under Privacy. Other systems have it on the Taskbar page and have not been looked at |
| S-14 | Partly. Codes are replaced on X11 and, in our own session, in apps that take text from the desktop. On Windows they were tried in a small app on a machine of GitHub. Other Wayland desktops and macOS do not have it |
| T-19 | Done on Linux. The Windows part compiles and has not been tried on a real taskbar yet |
| D-01 | Done on Linux. Not tried with two displays |
| D-02 | Done on Linux. Weather, player, photos and tasks were tried in the test box with made-up services. No real player, folder window or weather answer was tried |
| D-03 | Partly. Works on X11, tried with a GTK window and the taskbar. A browser and FileWiz are not tried, and Wayland is missing |
| D-04 | Done on Linux. Every display keeps its own places. In an automatic order and with stacks the icons stay on the main display. Tried on X11 with one screen cut in two, not with two real displays. A screen that comes back on another connector counts as a new one |
| D-05 | Done on Linux. Pictures for several displays are not tried |
| D-06 | Done on Linux |
| D-07 | Done on Linux. Trash folders of other drives are only covered by unit tests |
| D-08 | Done on Linux. Icons and widgets of a display that is gone show on the main one, and go back with it. Turning is covered by a test of the calculation only, and no real display was unplugged |
| D-09 | Partly. On Linux a video plays behind the icons with GStreamer. In the test box it stood still when covered, in full screen, on battery, in power saving and with animations off and went on afterwards, on X11 and in our own session. Not tried with a graphics card, a real battery, more than one display or another format than WebM. Our own pictures do not move. Not on Windows or macOS |
| W-01, W-02, W-03, W-04, W-07, W-09, W-10, W-11 | Built in our own window manager and tested in the box. Not yet used in a real session |
| W-02 on X11 | The overview and the previews over the taskbar have live pictures, tested in the box with the case `previews_x11`. Not tried on a real desktop or with many large windows. Alt+Tab is still the one of the desktop there |
| W-05, W-08 | Built for every system. Shown in the box with our own window manager and on X11. Not tried on Windows or with two displays |
| W-06 | Built in our own window manager. The decisions are tested, plugging displays in and out is not |
| W-12 | Done in our own window manager. The case `together` shows it |
| C-18 | Partly. The old windows are gone from Start and search, "More tools" is empty in Cinnamon and in our own session, and there a link to an old window opens our page. Links that go through D-Bus instead of a program are not caught. GNOME and KDE Plasma still have entries in "More tools" and were not looked at |
| C-03 | Done on Linux with a made-up account service. Signing in opens the window of the system. No real account was added, changed or removed |
| C-01 | Done on Linux with a made-up disk service. Not tried on real drives yet |
| C-02 | Partly. Erasing says what is lost, asks for the name of the drive and refuses drives of the system. Changing parts is left to DiskWiz |
| C-04 | Done on computers with apt. The script behind the page is tried with the real apt: wrong and unsigned sources are refused, and every change can be undone |
| C-06 | Done with Timeshift. A small virtual computer went back and started again. Not where the list of drives names them by label |
| C-07, C-08, C-09 | Done on Linux with made-up devices. Not tried with real ones |
| C-10 | Done for computers that start with GRUB, tested on a made-up one and with the real tools on a server of GitHub, where a copy of the drive started from the new list. A new list replaces the old one only after it was looked over. Nobody has restarted their own computer with it yet. Other start programs, such as systemd-boot, are not covered |
| C-12 | Done on Linux with a made-up store and made-up apps. "Last use" only exists for location, and camera and microphone show "In use now". Ordinary packages cannot be limited. Not tried on real apps |
| C-13 | Done on Linux |
| C-14 | Done on Linux |
| C-15 | Done on Linux. The power mode, the colors and the switch for animations are not listed yet |
| C-16 | Done on Linux. Own commands and sound files are left out |
| C-17 | Done on Linux. It opens by itself when the settings folder is empty and there is no log. On Windows and macOS it only opens from About |
| C-20 | Partly. Apps, Printers, Updates, Bluetooth, Language & region, Accounts and Power & sleep are on Windows and were looked at on a test machine of GitHub. No change was tried on a real computer, and Bluetooth has not been tried with an adapter. A battery and a lid have not been tried. See [windows.md](windows.md) |
| C-24 | Partly. Per network and day on Linux, tested with made-up counters, not yet compared over a real day. Nothing gives numbers per app without administrator rights, so that part is left out |
| C-23 | Partly. Built for our own window manager and for Windows; Cinnamon and GNOME keep their own. The calculations and what is written to a display are unit tested. Writing and restoring is tried on the virtual display of the kernel. Never tried on a real display, and Windows never on a real computer. macOS has its own |
| L-01 | Built, and tested on a small virtual computer. Off until someone outside has reviewed it |
| L-02 | Done in our own window manager with a made-up player and made-up apps. The text of a message is hidden until it is allowed |
| L-08 | Done on Linux with a made-up keyring of GNOME Keyring. KWallet, the question for a keyring with its own password, and Windows are not tried |
| L-03 | Built, and tested on a small virtual computer. The package of LoginWiz sets it up and brings back the old screen when ours fails. Off until someone outside has reviewed it |
| T-07 | Done in our own session: the other windows fade while the pointer rests on a preview. Other window managers do not let us fade them |
| T-12 | Done on Linux, with the choice of windows for each bar. Two displays were only tried as two halves of one X11 screen. Windows has a bar on each display, without the choice |
| T-17 | Done on Linux, on X11 and in our own window manager. Windows keeps the taskbar at the bottom and does not show the two options. |
| X-06 | Done on Linux. Every page, panel and widget was looked at in light and in high contrast. Windows can also follow the system. That part compiles and has not been tried |
| G-04 | Done on Linux. Three drafts of each were drawn and the calm one was chosen. Start, search and quick settings are built: no boxes around things, one list of switches, volume and brightness at the top. Brightness is Linux only. Settings has pictures beside the page names and thin outlines around the sidebar, groups and Home tiles |
| G-05 | Done on Linux: a soft copy of the desktop picture shines through the taskbar, panels, menus and pop-ups, and panels have a shadow. It stays plain in high contrast, or when another program draws the desktop. On Windows the picture shines through as well, but without a shadow, and that was only built |
| G-06 | Done on Linux. On Windows a look keeps the colors, the taskbar and Start, but not the picture, and cannot be sent as a file yet |
| G-07 | Done on Linux, with a color of one's own beside it. Not tried on Windows |
| G-08 | Mostly done. The shared set has the bell, alarm, calendar, printer, pin and other icons that were missing. A few signs in the tray are still drawn by the taskbar itself |
| G-09 | Partly, on Linux. Text size and room between things are on the Themes page. A case in the test box lists every text that does not fit, on every page at very large text. No page cuts a name of an option or of a page. Still cut: technical names of file kinds and long addresses. The file window does not follow, and the shared rows and cards keep their height |
| G-02 | Mostly done. Buttons in panels, the Power menu and the switches in quick settings are the shared controls. The lists of keys and of file kinds draw their own rows, since the shared one has no columns |
| G-03 | Started. The gallery has the buttons, switches, fields and movements |
| G-10 | Done for notifications, desktop icons, widgets and apps on the taskbar, and for workspaces in our own window manager. They keep the speed of the hand and go too far at most once |
| G-12 | Done on Linux, tested in the box with made-up players and through libXcursor. Built for Windows and not used there yet. In our own session, plugging in a device has no sound yet. macOS has no official way |
| G-11 | Done on Linux: ten pictures in light and dark, drawn at the size of each display. One for 2560 x 1440 took between 0.13 and 0.6 s on a laptop, also in a build for development. Two displays were only tried as two parts of one X11 screen. On Windows the separate desktop has them, which compiles and has not been tried |
| G-13 | Done: [How a page is made](design.md). Its pictures come from the case `design` in the test box |
| G-14 | Mostly done. The taskbar, desktop icons, widgets, date, background size, title bar buttons, place of new windows and Alt+Tab have them |
| A-01 | Done on Linux, also for the desktop icons. On Windows, CopyWiz copies when no question has to be asked. Windows still does the rest |
| A-02 | Partly. The Trash is a folder in FileWiz on Linux, with put back, delete forever and empty. Network places, phones and cloud folders are missing |
| A-03 | Done in FileWiz on Linux when ZipWiz is installed. Tried with ZIP archives in the window. Windows compiles and has not been tried |
| A-04 | Done in FileWiz. PDF pages, videos and the length of sounds only on Linux. Only PNG and JPEG show as pictures. The window on Windows was not looked at |
| A-05 | Done on Linux, on X11, in the test box. Portals before 1.21 need the installed package. Wayland apps get a window that does not belong to theirs. Only apps that use the desktop portal show it |
| A-06 | Done on Linux, on X11 and in our own window manager. Not tried with two displays or a scaled screen. Windows and macOS keep their own |
| A-07 | Done on Linux, on X11 and in our own window manager, in the test box with test tones instead of sound. Not tried with a real sound service, a microphone, two real displays, a scaled screen, real sleep or a real sign-out. No sound or video outside WebM, and no pause. Windows and macOS keep their own |
| A-08 | Done on Linux on X11 and in our own window manager, tested with made-up programs. In our own window manager a Wayland app cannot paste large things straight from an X11 program. Built for Windows, text and PNG pictures only, not tried there. It does not paste by itself |
| A-09 | Done on Linux. Typed into a GTK field on X11 in the test box. In our own window manager only apps with `text-input-v3` are typed into, others get it on the clipboard. It opens where the clipboard history does, not at the text cursor. Windows and macOS keep their own panels |
| A-16 | Done in FileWiz on Linux: "Used by…" in the menu, and by itself when the system says that something is in use. Tried with made-up programs. Windows compiles and has not been tried |
| A-10 | Done on Linux. The color picker, and "Copy text from the screen" with Tesseract, in the language of the person with help from English. Tested in the box with a made-up letter in English and Swedish, not with photos or other alphabets. Windows and macOS have their own |
| A-14 | Done on X11 desktops and in our own session. A page of 3,000 rows comes out with every row once, also with a header, a footer and a line at the edge that GTK draws. Tried with a GTK 3 window only, not with a browser. Not on Windows and not on other Wayland desktops |
| A-15 | Done on Linux |
| A-17 | Done on Linux, tested with a made-up home folder only. Nobody has run it on a real one. Windows and macOS do not show it |
| A-12 | Partly. StoreWiz installs and updates Wiz apps. System packages and Flatpak are not in it |
| A-13 | Done. A window shows PNG, JPEG and PDF, and the arrow keys go through the folder. A photo of 12 million pixels took 2 s in a build for development, and nobody has measured a finished one yet. On Windows it was only built |
| X-01 | Done on Linux. The case `raw_crash` kills the taskbar and the desktop and times their return. On Windows the same code was not run, and the `--session` desktop only returns to the usual one |
| X-02 | Partly. Safe mode leaves out the colors, tray icons and our desktop. The size and parts of the taskbar stay as saved. `raw_crash_loop` |
| X-08 | Partly. 100, 125, 150 and 200 % are tried on X11 in the test box. At 150 % and more on a 1080p screen the desktop menu now stays above the taskbar. X11 has one scale for all displays. Two displays of different scale in our own window manager are not tried |
| X-13 | Done on Linux with `shellwiz --try`, tested in the box with a pretend Cinnamon. The case `raw_trial` compares every file before and after. Nothing like it on Windows yet, where `--preview` shows a window |
| X-03 | Partly. The taskbar and the desktop wake up when something changes instead of looking about ten times a second. A development build counts its pictures and notes the reasons in the log once a minute, and so does a finished one with `SHELLWIZ_FRAMES` set to a number of seconds. The case `idle` fails above two a second. In the test box a finished build used about 0.4 % of a processor for the taskbar and 0.2 % for the desktop. Memory and the start have no limit yet |
| X-04 | Partly. The taskbar, Start, search, quick settings, the calendar and the desktop are used with keys alone in the case `raw_keyboard`. Shift+F10 and the menu key open the menus, and Ctrl+arrows move things. `raw_keyboard_pages` goes through all pages of Settings with Tab, and the page follows. On Windows no key brings the keyboard to the desktop. Dragging tray icons and grouping in Start still want a mouse or a right-click menu. Not tried on a real computer with the mouse unplugged |
| X-05 | Partly. The controls of the taskbar, the desktop, the panels and the settings pages have names, checked in the box by `raw_access`. Every window can be read, with a changed copy of the drawing library in `third-party/eframe`. Nobody has listened with a real screen reader. Windows and macOS were not tried |
| X-12 | Done on Linux: the Problems page, tested with made-up logs. A name in the middle of a sentence cannot always be recognized |
| X-14 | Done on Linux with a program that always crashes, in `raw_crash_loop` with a pretend Cinnamon. On Windows only the decision is tested, and nobody has run it |
| R-01 | Partly. Every pull request is built and tested for Linux and Windows, the window manager is tested, and on Linux the screens are looked at (`tests/box/screens.sh`). Mac builds are off, and no picture test runs on Windows or macOS. Which checks a merge requires is a setting of the repository |
| R-02 | Done for the taskbar. The DEB, the RPM and the Arch package are installed, opened and removed in clean containers of Ubuntu, Debian, Fedora and Arch for every change, and nothing stays behind. Signing in to the desktop is tried on the small virtual computer with the programs alone, not with an installed package. The ExeWiz file starts without installing. None of them is in a release yet |
| R-04 | Partly. On Windows a version that waits is installed at the next start, and one that crashes or shows nothing goes back to the one before by itself. Tried with real programs on a machine of GitHub. Fetching a signed version is there too, and stays off until there is a key. On Linux the packages of the system do this |
| R-07 | Partly. On Windows one setup installs, updates and removes, and removing brings the Windows desktop back. On Linux each system has its own package, and removing it leaves the other desktops as they were. There is nothing for macOS |
| R-06 | Done: [every item on each system](systems.md). A test fails when an item is missing from it. What is in the table comes from the code and this table, and nothing was tried on Windows or a Mac for it |
| R-09 | Done for Linux: [help pages](help/README.md), with pictures that `tests/box/help.sh` makes anew. The pictures are not remade on every change, and there are none of Windows |

## Already there

On Linux today: the taskbar, Start with search, the tray, notifications, the calendar, quick settings, sound per app, the desktop with icons, wallpaper and widgets, window previews, and Settings with 49 pages, three of them only when the device is there. Changes from Settings go straight to the system. All of this is a preview and waits for review.

## One header everywhere, without hacks

The header is one piece of our own code in `wiz-ui`. How far it reaches depends on what each system allows.

| Windows of | Linux | Windows | macOS |
| --- | --- | --- | --- |
| Our own apps | Our header | Our header | Our header |
| Other apps that let the system draw the bar | Our header, drawn by our own window manager (H-06) | Windows draws the bar. We can only match its colors (H-08) | macOS draws the bar. There is no official way to change it |
| Other apps that draw their own bar, such as browsers | The app decides. Many have a setting for the system's bar (H-07) | The app decides | The app decides |

In the X11 session, other Linux apps get our colors, bar height and buttons through an ordinary theme. The app icon and the name on the left need our own window manager.

## 1. Shared parts

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| F-01 | Split the biggest files (`surfaces.rs`, `desktop.rs`, `main.rs`, `model.rs`, `tray.rs`) by feature | No file is over 700 lines, all tests pass, and the pictures before and after are the same | 0 |
| F-02 | Settings pages register themselves | Adding a page touches only its own files and one line in a list | 0 |
| F-03 | One options file for the taskbar, Start, panels and desktop | Every option has a type and a default, is saved safely, and an old file still loads | 0 |
| F-04 | One motion kit in `wiz-ui`: enter, leave, move, resize, press | A demo window shows each one, and the switch for animations stops them all | 0 |
| F-05 | The sealed test box in this repository | One command opens any page or panel on a private screen, clicks through it and saves pictures | 0 |
| F-06 | Picture tests | A changed pixel area fails the test and saves the difference as a picture | 0 |
| F-07 | One list of actions, such as "open Start" or "mute" | Shortcuts, gestures, hot corners and search all use the same list | 0 |

## 2. Headers and window frames

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| H-01 | Sizes, colors and states of the header in one place in `wiz-ui` | The apps, the Linux theme and the window manager read the same values | 1 |
| H-02 | Our header in every Wiz app with a window: CopyWiz, SearchWiz, ZipWiz, SpaceWiz, DiskWiz, TaskWiz, StartWiz, ExeWiz, ApiWiz, GrepWiz, HashWiz, WatchWiz, BenchWiz, FileWiz, KeyWiz | A picture of each app shows the same bar, and no system bar is left | 1 |
| H-03 | Our header on small windows and dialogs too | Questions, pickers and properties windows match | 1 |
| H-04 | The bar behaves as people expect | Double click, right click, dragging to an edge, and the layouts of Windows 11 over the maximize button all work | 1 |
| H-05 | Choose the base for our own window manager: Smithay (our own code in Rust) or labwc (existing, set up by us) | A small test of each runs three apps, including an old X11 app. The choice and the reasons are written down | 1 |
| H-06 | Our own window manager draws the header for other apps | A text editor, a terminal and an old X11 app show our bar with icon and name, and moving, resizing and closing work | 4 |
| H-07 | Help for apps that draw their own bar | Settings lists the installed ones and changes only what the app itself offers a setting for | 4 |
| H-08 | Matching bar colors for other apps on Windows 11 | First prove that the official call works on other apps' windows. Then the colors follow our theme, and return when turned off | 5 |
| H-09 | Our header on macOS | Our apps look the same there, and full screen, the menu bar and keyboard control work | 5 |
| H-10 | A header check that runs on every change | One command opens every app and compares the bars. A difference fails | 0 |
| H-11 | Our colors in Qt apps on Linux | A Qt app and a GTK app side by side have the same colors, bar height and buttons | 3 |
| H-12 | One focus look | The window in use is easy to tell from the others, in the same way for every app | 4 |

## 3. Motion

Fast and quiet: most movements take 80 to 160 ms. All of them follow the one switch in Themes and the system's own setting for less motion.

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| M-01 | Start rises and fades in, and leaves faster than it came | Opening shows the first frame within 50 ms of the key press | 1 |
| M-02 | Panels grow out of the button they belong to | Network, sound, calendar, previews and notifications all do | 1 |
| M-03 | Changing from one panel to another reshapes the panel | Nothing flashes closed and open | 1 |
| M-04 | Settings pages slide in from the side you came from | Fast clicking never shows two pages mixed | 1 |
| M-05 | "More options" and questions open with a smooth height | The content below moves along | 1 |
| M-06 | Taskbar icons come and go smoothly, and the others make room | Opening ten apps quickly stays smooth | 1 |
| M-07 | A pressed app icon answers at once and pulses until its window is there | It stops after a few seconds when no window comes | 1 |
| M-08 | Dragging an icon moves its neighbors out of the way | The order is the same after a restart | 1 |
| M-09 | Previews glide from one app to the next | The picture and the name change together | 1 |
| M-10 | Notifications slide in, stack, and can be swiped away | Five at once stay readable | 1 |
| M-11 | Switches, sliders, checks and lists ease into place | All Wiz apps get it from `wiz-ui` | 1 |
| M-12 | Search results change places instead of jumping | The marked result never moves away under the finger | 1 |
| M-13 | Desktop icons settle after a drop, and the selection box fades | Works with 100 icons | 2 |
| M-14 | A calm bar in the middle for volume, brightness, Caps Lock and layout | It follows the keys without delay and never takes the focus | 2 |
| M-15 | Windows open, close, and shrink into their taskbar button | Works for every app in our window manager | 4 |
| M-16 | Workspaces slide, and follow the fingers on a touchpad | A half swipe can be taken back | 4 |
| M-17 | Speed test for motion | No dropped frames on built-in graphics, and no drawing at all while nothing moves | 0 |

## 4. Taskbar

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| T-01 | Hide automatically: never, always, or when a window covers it | It returns at the screen edge and does not flicker | 2 |
| T-02 | Three heights | Icons, text and panels follow | 2 |
| T-03 | Group windows by app, or show each with its name | Choice in Settings, also "only when full" | 2 |
| T-04 | Counts and progress on app icons | An app that reports unread messages or a download shows it | 2 |
| T-05 | Middle click opens a new window, and the wheel changes windows | Both can be changed or turned off | 2 |
| T-06 | Super and a number starts or shows that app | The numbers show while Super is held | 2 |
| T-07 | Peek: hold the pointer on a preview to see only that window | Leaving puts everything back | 2 |
| T-08 | Drop a file on an app icon to open it there | An app that cannot open it says so | 2 |
| T-09 | Recent files and app tasks in the right-click menu | Follows the privacy setting for recent files | 2 |
| T-10 | Clock choices: seconds, weekday, week number, own format, second time zone | Visible at once in the bar | 2 |
| T-11 | Battery text: percent, time left or none | Correct with two batteries | 2 |
| T-12 | A taskbar on every display | Each shows its own windows or all, and a removed display leaves nothing behind | 2 |
| T-13 | Tray icons of older apps | An app with an old-style tray icon shows it and its menu opens | 2 |
| T-14 | Choose and order tray icons by dragging | Stays after a restart | 2 |
| T-15 | Network icon with signal strength, cable, VPN and "no internet" | Checked for all five states | 2 |
| T-16 | Small meters for processor, memory, graphics and network | Each can be turned on alone, updates once a second, and costs under 0.1 % processor | 2 |
| T-17 | The bar on any edge, full width or as a floating dock | Bottom, top, left and right work with panels, previews and windows in full screen | 2 |
| T-18 | Buttons of the app under its preview | A music player shows previous, play and next there | 2 |
| T-19 | New and closed windows show on the taskbar at once | Within a tenth of a second, without looking at the windows over and over | 1 |

## 5. Start and search

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| S-01 | Find single options, not only pages | "night light" opens the right page and marks the row | 2 |
| S-02 | Calculate, convert units and time zones in the search field | 15 % of 80, 5 km in miles and 9:00 in Tokyo work without internet | 2 |
| S-03 | Run a command from search | `>` starts it, with a choice to run it in a terminal | 2 |
| S-04 | Recent and recently installed apps and files | Can be turned off, and then keeps nothing | 2 |
| S-05 | Folders for pinned apps | Drop one app on another | 2 |
| S-06 | Actions on a result | Open, open as administrator, show in folder, pin, uninstall, copy the path | 2 |
| S-07 | File search through SearchWiz | A name in a million files shows in under 100 ms | 2 |
| S-08 | Quick actions: lock, sleep, dark, mute, empty Trash | Each asks first when something can be lost | 2 |
| S-09 | Learn from use | The app you choose most for a word comes first, all on this computer | 2 |
| S-10 | Start sizes: compact, normal and full screen | Usable with keyboard, mouse and touch | 2 |
| S-11 | End a program by typing `kill` and its name | Shows what will be closed, asks first, and never offers parts of the system | 2 |
| S-12 | Search the text inside files through GrepWiz | The first results come while it still searches, and plain text, PDF and office files work | 2 |
| S-13 | Leave out folders, and keep a result at the top | Both can be done from the right-click menu of a result and undone in Settings | 2 |
| S-14 | Short codes that become longer text | Works in other apps, stays off in password fields, and can be turned off per app | 5 |
| S-15 | A launcher in the middle of the screen | The Win key opens it with search, settings, apps and files, and the Start button can be hidden | 1 |

## 6. Panels and notifications

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| Q-01 | Tiles that can be added, removed and moved | Wi-Fi, Bluetooth, night light, quiet mode, airplane mode, power mode, keyboard light, hotspot | 2 |
| Q-02 | Choose the speaker and microphone in the sound panel | The sound moves at once | 2 |
| Q-03 | Player controls with cover and progress | Works with two players open | 2 |
| Q-04 | Notification center: grouped by app, with actions and replies | An action works from the list too | 2 |
| Q-05 | Quiet mode with times, full screen and exceptions | Survives a new sign-in | 2 |
| Q-06 | Events in the calendar | From local calendars and online accounts, with a reminder | 3 |
| Q-07 | Week numbers and clocks for other cities | Follows the region | 2 |
| Q-08 | Battery panel: laptop, mouse, headset, power mode, what uses the most | Values match the system | 2 |
| Q-09 | Remove USB drives safely from the tray | Says when the drive can be pulled out, and why not | 2 |
| Q-10 | A sign when the microphone, camera or screen is in use | Names the app, and can stop screen sharing | 4 |
| Q-11 | Timer, alarm and stopwatch | An alarm rings after sleep too, or says that it cannot | 5 |

## 7. Desktop

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| D-01 | Add, move, resize and remove widgets | An edit mode with a list of widgets | 2 |
| D-02 | More widgets: weather, notes, player, photos, network, tasks, world clock | Weather asks before it uses the internet | 2 |
| D-03 | Drag files from the desktop into other apps | Works for a browser and FileWiz | 2 |
| D-04 | Icon size, grid, sorting and stacks by kind | Every display keeps its own places | 2 |
| D-05 | Wallpapers: slideshow, one per display, plain colors | No flash when it changes | 2 |
| D-06 | New file from a template | Templates come from the user's own folder | 2 |
| D-07 | Trash with restore, and size | Restores to the old place | 5 |
| D-08 | Several displays: plug in, unplug, rotate | Icons and widgets never end up out of sight | 4 |
| D-09 | Video as wallpaper | Pauses when a window covers it, in full screen and on battery | 5 |

## 8. Windows and workspaces

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| W-01 | Our own Alt+Tab with live pictures | Works with 30 windows, and Q closes one | 4 |
| W-02 | Overview of all windows and workspaces | Opens with a key, a corner or a swipe, and typing starts a search | 4 |
| W-03 | Snap areas while dragging, and layouts over the maximize button | Halves, thirds, quarters and own layouts | 4 |
| W-04 | Snap assist | After one window is placed, the others are offered for the free side | 4 |
| W-05 | Save and restore a set of windows | One click opens the same apps in the same places | 5 |
| W-06 | Windows remember their place for each set of displays | Undocking and docking puts everything back | 4 |
| W-07 | Always on top, see-through, and keep on all workspaces | In the menu of the bar | 4 |
| W-08 | Rules for apps: workspace, display, size | A rule is made from the open window | 4 |
| W-09 | An app that does not answer | Is shown as such, and can be waited for or closed | 4 |
| W-10 | Windows snap to edges and to each other while dragging | The distance can be set, and a key held down turns it off for one move | 4 |
| W-11 | Tile all open windows with one command, and undo it | The old places come back exactly | 4 |
| W-12 | Snapped windows come back as a group | Choosing one in Alt+Tab or the taskbar brings the others with it | 4 |

## 9. Settings that replace the system's own

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| C-01 | Disks: connect, eject, health, names, start with the computer | No other disk tool is needed for daily use | 3 |
| C-02 | Format and partition through DiskWiz | Shows exactly what is lost, and never offers the system disk | 3 |
| C-03 | Online accounts for mail, calendar and files | Add, sign in again and remove | 3 |
| C-04 | App sources: official, extra and keys, with the fastest mirror | A wrong source can be undone | 3 |
| C-05 | Drivers, also for graphics | Shows what is in use and how to go back | 3 |
| C-06 | Restore a snapshot | A test computer returns to the earlier day | 3 |
| C-07 | Color profiles for displays and printers | A profile file can be added and chosen | 3 |
| C-08 | Drawing tablets: area, buttons, pressure | Shown only with a tablet connected | 3 |
| C-09 | Thunderbolt and docks | Allow once, always or never | 3 |
| C-10 | Start menu of the computer: wait time, last choice | Cannot be saved in a state that does not start | 3 |
| C-11 | Fingerprints | Add, name, test and remove | 4 |
| C-12 | App permissions: camera, microphone, location, files | Per app, with the last use | 3 |
| C-13 | Open files with: every file kind | Change one kind or all kinds of an app | 3 |
| C-14 | Hardware list and problem reports | Can be copied without names and serial numbers | 3 |
| C-15 | "What I changed" with reset for each | Lists every value that differs from the default | 3 |
| C-16 | Save all settings to a file and load them on another computer | Shows what will change first, and leaves passwords out | 3 |
| C-17 | Welcome guide on the first start | Theme, taskbar, apps, privacy, in under two minutes, and can be skipped | 3 |
| C-18 | Old settings windows gone | They are no longer in Start, menus or the tray, "More tools" is empty and removed, and an old link opens our page | 3 |
| C-19 | A safety net for risky changes | Display, network and input changes return by themselves without a confirmation | 3 |
| C-20 | The same pages on Windows | Bluetooth, apps, printers, updates, power, accounts and language through Windows' own interfaces | 5 |
| C-21 | The same pages on macOS | What Apple allows is built in, and the rest opens the right page of System Settings | 5 |
| C-22 | Scanners | Find, scan to picture or PDF | 5 |
| C-23 | Night light and color temperature on every system | Follows sunset, fades slowly, and the display keeps its color profile | 5 |
| C-24 | Data used per network and per app | The numbers match the system's own counters after a day | 3 |

## 10. Lock screen, sign-in and security

The password always keeps working. A key or finger is an extra way in.

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| L-01 | Our own lock screen on Linux | If it stops, the screen stays locked. An outside review comes before it is the default | 4 |
| L-02 | Clock, picture, player and notifications on the lock screen | Private text stays hidden unless allowed | 4 |
| L-03 | Our own sign-in screen | The old one takes over if ours fails | 4 |
| L-04 | Security keys such as a YubiKey | Setup tests the key while the old way still works, and asks for a second key or keeps the password | 4 |
| L-05 | Lock when the key is pulled out | Off by default | 4 |
| L-06 | Our own window for administrator passwords | Shows which app asks and for what, and other apps cannot type into it | 4 |
| L-07 | Lock screen picture and security key guide on Windows | Uses only what Windows offers | 5 |
| L-08 | Keyring and saved passwords | List, search and remove, after the password | 5 |

## 11. Files and everyday tools

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| A-01 | Copying in FileWiz through CopyWiz | Speed, time left, pause and checked copies | 5 |
| A-02 | Trash, network places, phones and cloud folders in FileWiz | Each opens like a normal folder | 5 |
| A-03 | Archives in FileWiz through ZipWiz | Open like a folder, pack and unpack with a right click | 5 |
| A-04 | Quick look with the space bar | Pictures, text, PDF, video and sound | 5 |
| A-05 | FileWiz as the open and save window of other apps | A browser and a text editor show it | 5 |
| A-06 | Screenshots: area, window, delay, draw on it, copy | Opens with the Print key | 5 |
| A-07 | Record the screen, with or without sound | A plain video file and a clear sign while it records | 5 |
| A-08 | Clipboard history | Text and pictures, pins, never keeps passwords, off until chosen | 5 |
| A-09 | Emoji and symbols | Opens at the cursor and types into the app | 5 |
| A-10 | Color picker and text from a picture | Works on this computer without internet | 5 |
| A-11 | TaskWiz from the taskbar and with Ctrl+Shift+Esc | Opens in under a second, also on a busy computer | 5 |
| A-12 | Install and update apps in one place | System packages, Flatpak and Wiz apps, with sizes and reviews of what changes | 5 |
| A-13 | Viewer for pictures and PDF | Opens at once, and next with the arrow keys | 5 |
| A-14 | Screenshot of a whole scrolling page | A long page becomes one picture without doubled lines | 5 |
| A-15 | Keep a screenshot floating on the screen | Stays on top, can be moved, resized and closed, and is not in later screenshots | 5 |
| A-16 | Which program is using this file | FileWiz names it when something cannot be deleted, and offers to close it | 5 |
| A-17 | Clean up temporary files, with 30 days to undo | Shows every file first, and each one can be brought back | 5 |

## 12. Solid, fast and for everyone

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| X-01 | Restart after a crash without losing the state | Killing any part during use brings it back in two seconds, and open apps stay | 6 |
| X-02 | Safe mode after three crashes | Starts with defaults and says what was turned off | 6 |
| X-03 | Limits for memory, processor and start time | Under 0.5 % processor when idle, and a change that costs more fails the test | 6 |
| X-04 | Everything by keyboard | Each panel and page is used once with the mouse unplugged | 6 |
| X-05 | Screen reader | Start, the taskbar, panels and Settings are read out with names and states | 6 |
| X-06 | Light theme, high contrast, and dark by time of day | Every page and widget checked in all three | 6 |
| X-07 | Languages | All texts come from one place, and the first two translations are complete | 6 |
| X-08 | Very sharp and mixed displays | 100, 125, 150 and 200 %, also two displays at different sizes | 6 |
| X-09 | Touch and tablets | Larger targets, edge swipes and an on-screen keyboard | 6 |
| X-10 | Real computers | Intel, AMD and NVIDIA, a dock, two displays, sleep and wake, a week of use each | 6 |
| X-11 | Security review of everything that uses administrator rights | Done by someone who did not write it, and every finding is closed | 6 |
| X-12 | A log page with "copy for a report" | Contains no names, addresses or file names | 6 |
| X-13 | Try it for 15 minutes without installing | Afterwards the old taskbar is back and no file is left | 6 |
| X-14 | The old taskbar returns by itself if ours cannot start | Proved by a program that always crashes | 6 |

## 13. Systems and releases

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| R-01 | Checks on Linux, Windows and macOS for every change | Build, tests and the picture tests | 0 |
| R-02 | Linux packages: deb, rpm, Arch and ExeWiz | A clean computer installs, starts and removes it without leftovers | 6 |
| R-03 | The Wayland session as the main one | A normal day of work without falling back to X11 | 4 |
| R-04 | Updates in the background, with a way back | A broken update returns to the last working one by itself | 6 |
| R-05 | The macOS app | Taskbar, Start and Settings, and it asks only for the rights it needs | 5 |
| R-06 | The same features on Windows | A table with every item here and its state on all three systems | 5 |
| R-07 | One installer for all three systems | Picks the right parts, and can restore the old desktop | 6 |
| R-08 | Signed downloads | Windows, macOS and Linux check the signature | 6 |
| R-09 | Help pages with pictures made by the test box | They are always up to date | 6 |

## 14. Look and design

Our own look, the same on every system. DesignWiz holds the values and the icons, and `wiz-ui` turns them into controls.

| No. | What | Done when | Wave |
| --- | --- | --- | --- |
| G-01 | Colors, sizes, spacing, corners, shadows and text sizes in one file in DesignWiz | `wiz-ui`, the Linux theme and the web styles are made from it, and a test fails when they differ | 1 |
| G-02 | The missing controls: slider, dropdown, tabs, dialog, toast, tooltip, list row, tile, progress bar, empty page | Every app uses these, and no page draws its own version | 1 |
| G-03 | A gallery app with every control in every state | Mouse over, pressed, focused, disabled and error are shown side by side, and picture tests use it | 1 |
| G-04 | A fresh look for Start, the panels and Settings, drawn first and then built | Three drafts of each to choose from, then the chosen one on the real screen | 2 |
| G-05 | Depth: soft shadows, thin edges, and panels that let the background shine through | Falls back to a plain surface where the system cannot blend, and stays readable on any wallpaper | 2 |
| G-06 | Saved looks | Colors, bar, Start and wallpaper are saved as one look, switched with one click, and shared as a file | 2 |
| G-07 | Accent color from the wallpaper | Text on it always has enough contrast, and it can be turned off | 2 |
| G-08 | Complete icons: every settings page, tray state, action and file kind | No page shows a stand-in icon, and each one is clear at 16 pixels | 2 |
| G-09 | Text sizes and density: compact, normal, roomy | No text is cut off on any page in the picture tests | 2 |
| G-10 | Springs for things that are dragged or thrown | They stop where they should, never swing twice, and follow the switch for animations | 2 |
| G-11 | Our own wallpapers, in light and dark | Ten pictures that fit the palettes, sharp on large displays | 3 |
| G-12 | A mouse pointer and sounds that fit | Both are choices, and both are off until chosen | 5 |
| G-13 | Short design rules with pictures | Someone new can build a page that fits without asking | 3 |
| G-14 | A small drawing beside every choice about how the desktop looks | It is drawn from the options themselves, so it shows what will really happen, and is the same on every system | 1 |

## Rules for every item

- One shared solution for all three systems, with a small layer per system. No add-ons for one desktop, no patches to other apps, only interfaces the system offers.
- Works without internet, unless the item needs it. Nothing is sent anywhere without a choice.
- A change to the system shows the real value afterwards, and a refused password changes nothing.
- Short, plain words. The product name stays out of the interface.
- Pictures of the normal state, a change and an error belong to every item that can be seen.
