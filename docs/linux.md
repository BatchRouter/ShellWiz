# ShellWiz on Linux and macOS

ShellWiz is one codebase. Start, search, themes, Settings, the calendar and every panel are shared. Each system adds a small layer for windows, apps, sound, network and power. On Linux that layer is `src/linux`, chosen at compile time.

Status: preview. It runs on Linux Mint 22.3 (X11). The Wayland session has only run in tests.

## Three ways to run it

| Mode | How to start | What you get |
| --- | --- | --- |
| Taskbar on your current desktop | Run `shellwiz` | The taskbar, Start and Settings on an X11 desktop. On Cinnamon it takes the place of the bottom panel and the Super key |
| ShellWiz session | Choose **ShellWiz** on the login screen | The whole desktop: wallpaper, taskbar, Start, tray, notifications and FileWiz |
| ShellWiz session with its own window manager | Choose **ShellWiz (Wayland)** on the login screen, when the package has `wiz-windows` | The same desktop, where other apps get our header too. It is a preview that has only run in tests |

On Cinnamon the panel and its menu key come back when you exit, also after a crash. The desktop layer shows your wallpaper, icons and widgets. Turn it off under **Settings → Desktop**, and the desktop from before returns. Other desktops keep their panel, so move it away from the bottom edge first.

Your usual desktop stays on the login screen, so you can always go back to it.

The X11 session uses parts of the Cinnamon project that Mint, Ubuntu and Debian already carry: Muffin for windows, `cinnamon-session` for sign-in and sign-out, its settings services and its lock screen. If the taskbar stops, it starts again and open apps keep running, as described below.

## Try it for 15 minutes

```sh
shellwiz --try
```

This starts the desktop next to the one you use now, without installing anything. The taskbar shows how many minutes are left. Click there for 15 more minutes or to end it at once. When the time is up, the panel from before comes back and a window says so. Exit taskbar, Ctrl+C and closing the terminal end the trial in the same way.

Its settings, layout and log are kept in a folder in memory, which is removed at the end. Settings from before stay as they were. The shared colors of the Wiz apps and the theme of other apps are put back if you changed them. What you change in the system itself stays, for example the volume, the desktop picture or a network, and so do files you make.

If the computer loses power or the trial is killed with `kill -9`, nothing is put back. Then the folder in memory is gone after the next start, but a changed theme stays.

## Install a Linux package

Download the package for your system from the [v0.1.20 release](https://github.com/BatchRouter/ShellWiz/releases/tag/v0.1.20) and the matching [SHA256SUMS](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.20/SHA256SUMS). The packages include the X11 and Wayland sessions. Installing adds choices to the login screen. Your usual session stays available. The Wayland lock screen is off by default and still needs independent review.

Open a terminal in the download folder. Run the command for your system only. Compare the checksum with the matching line in `SHA256SUMS` before installing.

| System | Check | Install |
| --- | --- | --- |
| Ubuntu 24.04 or Debian 13 | `sha256sum shellwiz-linux-x64.deb` | `sudo apt install ./shellwiz-linux-x64.deb` |
| Fedora | `sha256sum shellwiz-linux-x64.rpm` | `sudo dnf install ./shellwiz-linux-x64.rpm` |
| Arch Linux | `sha256sum shellwiz-linux-x64.pkg.tar.zst` | `sudo pacman -U ./shellwiz-linux-x64.pkg.tar.zst` |

On an X11 desktop, run `shellwiz --try` for the timed trial. To try the whole desktop, save your work, sign out and choose **ShellWiz** on the login screen.

## Build and install from source

You need stable Rust on x64 Linux.

```sh
cargo build --release --locked
packaging/linux/deb.sh target/release/shellwiz package
sudo apt install ./package/shellwiz_*.deb
```

Other Linux apps may be using the ShellWiz theme. Turn it off under **Settings → Themes** first, so the theme from before returns. Then remove ShellWiz with `sudo apt remove shellwiz`. On Fedora it is `sudo dnf remove shellwiz`, and on Arch `sudo pacman -R shellwiz`.

ShellWiz writes its log to `~/.local/state/ShellWiz/ShellWiz.log`. Only your account can read it. Past 1 MB it becomes `ShellWiz.old.log` and a new one starts.

To try only the taskbar without installing, run `packaging/linux/ewz.sh target/release/shellwiz package` with [ExeWiz](https://batchrouter.github.io/ExeWiz/) installed and open the file it makes.

## When something crashes

`shellwiz` only starts a second copy of itself and waits for it, without using the processor. That copy shows the taskbar. If it ends without being asked to, it is back within a moment, with the settings page that was open. Open apps are not touched, and on Cinnamon the panel stays hidden meanwhile. The taskbars of other displays and the desktop are started again by the taskbar. Exit taskbar, `shellwiz --exit`, signing out and ending the first process do not start anything again. Live mode has its own restart and does not use this.

Three ends within a minute start safe mode: the default colors, no tray icons of apps and no desktop with icons, widgets and picture. A message says so and offers to try again with everything or to open Settings. The saved settings are not changed. The size of the taskbar and what it shows stay as saved.

A fourth end within that minute is the last. On Cinnamon the panel comes back. In the ShellWiz session a plain window offers to sign out; it needs `zenity` or `xmessage`, and without them the session signs out by itself. The count is kept in the runtime folder, so restarting the computer starts fresh.

**Settings → Problems** shows the last 200 lines of the log. **Copy for a report** copies exactly what is shown: the version, the system, the kind of session, the graphics card, the scale and the lines. Names of people, the computer, networks and open windows, paths, addresses and anything quoted are taken out first. Read it before you send it, because a name in the middle of a sentence cannot always be recognized.

On Windows the taskbar next to Explorer's starts again in the same way. The desktop that replaces Explorer's also does, and Explorer comes back after the fourth end. Nobody has run either on Windows. The `--session` desktop does not start again; it returns to the usual desktop, as before.

## Change the code while you use it

```bash
scripts/live.sh
```

This starts ShellWiz on your current desktop and watches `src`, `assets` and the Cargo files. When you save a change, it builds in the background and replaces the running version. The first build takes several minutes. Open apps keep running. An open Settings window opens again after an update, and other open panels close.

If a change does not build, the running version stays and a notification shows the first error. If the new version stops within three seconds, the last working one comes back. **Exit taskbar** or Ctrl+C ends live mode and brings the Cinnamon panel back.

Live mode only watches this repository. The shared header, the file browser and KeyWiz are separate repositories, so a change there needs a new pinned version first.

## Settings

Settings covers the system, so nobody needs the settings of the desktop underneath. Open a page directly with `shellwiz --settings <page>`, for example `shellwiz --settings sound`.

| Group | Pages |
| --- | --- |
| At the top | Home |
| Connections | Network, Bluetooth, VPN & proxy, Firewall |
| Devices | Display, Sound, Mouse & touchpad, Gestures, Keyboard, Printers. Scanners once one was found, or through search. With the device connected also Color profiles, Drawing tablet, Thunderbolt & docks |
| Appearance | Themes, Fonts, Desktop, Taskbar, Icons |
| Apps | Apps, Open files with, Notifications, Windows & workspaces, Shortcuts |
| Personal | Accounts, Online accounts, Lock screen, Sign-in screen, Saved passwords, Privacy, App permissions, Language & region, Date & time, Accessibility |
| System | Power & sleep, Computer start, Updates, App sources, Storage, Disks, Hardware, Backup, What I changed, Desktop shell, More tools, Welcome, Problems, About this PC |

Start and the search inside Settings find pages and single options, such as "night light", and show where they are. Start leaves out the settings windows of Cinnamon and Mint that a page replaces, and a pinned one opens our page. In our own session, an app that starts `cinnamon-settings`, `gnome-control-center` or `systemsettings` gets our page as well. On another desktop those programs stay as they are. Those for applets, desklets and extensions stay in Start.

With nothing typed, Start shows the pinned apps and, below them, apps of the last seven days and the files used last. This can be switched off, and the list stays without files when the system keeps none. Dropping one pinned app on the middle of another makes a folder, and the right-click menu does the same with the keyboard. A right click on a result can keep it at the top or leave its folder out; both are listed with a way back under **Settings → Privacy**. Start can be compact, normal or cover the screen, chosen on the **Taskbar** page.

Names of files and folders come from SearchWiz (`srw`) once it has an index, and from `plocate` or `locate` until then. Without an index Start offers **Make file search faster**, which names the folders and lists them only after a click. That click also has SearchWiz's background watcher start at sign-in and now, so that the list follows later changes. The row shows from three letters on, and **Not now** among its actions (right arrow or Shift+F10) removes it for good.

The text inside files is searched only when asked, with the last row of the results or with `in:` in front of the words. It looks in Documents, Desktop and Downloads, or in the folder of `in Projects: words`, through GrepWiz (`gwz`). Word, Excel and OpenDocument files are read too, and PDF files where `pdftotext` is installed. Hidden folders, `node_modules`, links and files above 20 MB are left out, and so are the folders left out of search. It stops after 200 lines, when the words change and when the panel closes. Without `pdftotext` a last row says that PDF files were left out.

Each display has its own taskbar, which shows all windows or only those of its display. The previews of windows are live pictures, on X11 as long as the desktop draws its windows with effects. In the session with its own window manager, resting the pointer on a window's preview shows only that window. Both are chosen on the **Taskbar** page. There it can also be moved to the top, the left or the right, and made to float as a short dock instead of filling the edge.

Tray icons of older apps, which hand over a small X11 window, are shown as well. Only one program can keep them, so another tray that is already there, such as the one of Cinnamon, keeps its icons.

Left of the tray, a sign shows while a USB drive or memory card is connected, to open it or remove it safely, and while the microphone, camera or screen is in use, with the app's name and a button that mutes the microphone. Sharing of the screen is only seen where it goes through the sound and video service, and cannot be stopped from here. The sign needs `pw-dump`, which tells about changes by itself, so nothing is asked again and again. The calendar of the taskbar can show week numbers by the rules of the region and the clocks of up to four cities from the world clock. These choices are on the **Taskbar** and **Date & time** pages.

### Timer, alarm and stopwatch

The panel under the clock has a timer, an alarm and a stopwatch, and `timer 10` in the search starts a timer of ten minutes. While a timer runs, its time left stands beside the clock. What is up gives a notification with **Stop** and **Snooze**, also in quiet mode, and the alarm sound of the sound theme (`pw-play` or `paplay`) for at most a minute.

They are kept in `timers.json` in the settings folder. The first taskbar keeps them; the taskbars of other displays do not offer them. An alarm does not wake the computer. One that passed while it slept, or while the taskbar was off, rings when it is at most ten minutes late and is otherwise shown as missed. An alarm at a time that the clock skips in spring rings when the clock goes on.

### Events in the calendar

The calendar shows a dot on days with events and lists those of the chosen day. They are read from Evolution Data Server over the session bus, which also holds the calendars of online accounts, and nothing is ever written to it. The events of `.ics` files chosen on the **Date & time** page are shown with them, or alone where it is not installed. A reminder ten minutes before can be turned on there. It reads the calendar every five minutes, so an event that is added later than that before it begins can be missed. Events of a whole day give no reminder. What is in an event never goes into a log.

The reader is small. It knows repeating by day, week, month and year with an interval, a count, an end, weekdays, days of the month, months, exceptions and moved or cancelled times. It leaves out:

- Repeating by hour or less, and `BYSETPOS`, `BYWEEKNO`, `BYYEARDAY`, `BYHOUR` and the like. Such an event shows only the first time
- Weekdays counted within a whole year, such as the second Monday of the year
- Zones that are only described inside the file, such as the names that Outlook writes. Their times count as the time of this computer
- Places, descriptions, guests and tasks

**App permissions** reads and changes the permission store of the desktop portals, and limits Flatpak apps with `flatpak override --user`. A guide with a few choices opens on the first start and again from **About this PC**; debug builds only open it by themselves with `SHELLWIZ_FIRST_START` set. **Network** shows the data used per network for 60 days, counted once a minute from the kernel's counters and saved every ten minutes in `data-used.json` in the settings folder. Turning the count off deletes the file.

**App sources**, on computers with apt, lists what is set up in `/etc/apt`, turns sources on and off, removes and adds them, and measures other servers with `curl` or `wget`. A source that is turned on, added or moved is first read by itself with `apt-get update` and lists of its own; if that fails, nothing changes. The files from before the last change stay in `/var/backups/shellwiz-sources` for one undo. A debug build reads a made-up computer in `SHELLWIZ_SOURCES_ROOT`.

**Backup** goes back to a snapshot with `timeshift --restore --snapshot <name> --skip-grub --scripted --yes`, so the boot loader stays as it is. It needs the drive with the snapshots, and power from the wall or over 30 % battery. It cannot start where `/etc/fstab` names the drives by label, because Timeshift then finds no drive. How often snapshots are saved is changed in `/etc/timeshift/timeshift.json`, and Timeshift sets its own timers by it. `tests/restore` does all of this on a small virtual computer.

**Saved passwords** lists what apps keep in the keyring of the system, over `org.freedesktop.secrets`, which GNOME Keyring and KWallet offer. It asks for your own password first and closes again after five minutes without a key or a click. A shown password hides after 30 seconds and cannot be copied with a button. The check runs `passwd` and stops at the question for the new password, so nothing changes. It keeps out somebody who sits down at your computer. Programs that run as you can read the keyring without this page, as on every desktop.

**Scanners** scans with `scanimage` from SANE. It looks for scanners only when the page opens or on **Look again**, which can take a minute with scanners on the network. **Look first** shows a quick picture with a frame to drag. **Scan** writes a PNG or a PDF into the chosen folder, `Scans` in your pictures at first, and never over a file. **Add a page** and **Finish** make one PDF of several pages. A paper feeder is scanned until it is empty.

**Fingerprints** is a card on **Accounts**, shown when `net.reactivated.Fprint` (fprintd or open-fprintd) has a reader. It adds, tests and removes the fingers of your own account, and asks for your password before adding or removing. It says whether PAM uses `pam_fprintd`, and never changes that. A reader that does not choose by itself asks for one finger in a test, and one that recognises any of them does not say which it was.

**Online accounts** lists the accounts of `org.gnome.OnlineAccounts`, which GNOME and Cinnamon use, and is there when that service is installed. It turns mail, calendars, contacts and files on or off for each one and removes an account after a question. Signing in shows a page of the provider, so **Sign in** opens the system's own window for that. The accounts are only read and changed over the session bus, and nothing about them goes into a log.

**More tools** opens windows of the system that have no page here. Cinnamon and our own session have none left, so the page is not in the list there.

Some changes can leave you without a picture, without a way to point and type, or without the old addresses. After one of those, Settings asks **Keep this change?** and puts the old value back after 15 seconds without an answer, also when it was closed. Someone who uses the computer from another one is also asked after turning off Wi-Fi or turning on the firewall.

Pages that need administrator rights ask through the system's own password window. A refused password changes nothing, and each page shows the real value after a change.

**What I changed** lists every value that differs from the default, with a button to set it back. It also saves all settings to a file. Loading that file on another computer first shows what will change. Passwords, networks, own commands and own files stay out of it, and the file cannot turn on the new lock screen.

## Light, dark and own colors

**Settings → Themes** has the light look, the dark one, and light by day with hours of your choice. High contrast is on the same page and under **Accessibility**. Besides the eight palettes there is a color of your own, and a color that follows the desktop picture. A color that is too pale or too dark for text is moved until it can be read.

**See-through panels** on the same page lets the desktop picture shine softly through the taskbar, its panels, menus and pop-ups. The program that draws the desktop keeps a small, blurred copy of what each display shows in `picture-soft.bin`, beside the settings. The taskbar mixes that copy into the color of a panel once, and only as far as text on it keeps a contrast of 4.5 to 1. Other windows never shine through. Panels stay plain in high contrast, in safe mode and while another program draws the desktop.

All Wiz apps follow within a second. They read `look.txt`, beside `theme.txt` in `shellwiz` in the configuration folder. With **Use these colors in other apps** on, apps that use GTK get the same colors, and a change between light and dark also tells the desktop, so that websites can follow.

**Saved looks**, on the same page, keep the colors, the taskbar, Start and what is behind the icons together, and one click changes all of it. They are in `looks.json` in the settings folder. **Save to a file** writes one look with its picture into a `.look` file for somebody else. The picture is packed anew, so nothing goes along that a camera noted in it, such as where a photo was taken. A folder of pictures, or one picture for each display, stays on this computer. Loading such a file puts its picture into your pictures folder.

## Text size and room

**Settings → Themes** has **Text size** (small, normal, large, very large: 0.9, 1, 1.15 and 1.3) and **Room between things** (compact, normal, roomy). Both work at once. The text is scaled where the fonts are, so every text follows, also where its size is written out. The room changes the gaps and buttons, the rows of Settings, the apps on the taskbar and the desktop icons. Rows and cards of the shared controls have fixed heights and stay as they are, and so do the file window and the other Wiz apps.

**Window corners** (0, 4 or 8 points) and **Line around windows** (1 or 2 points) are values of DesignWiz, and all Wiz apps read the choice from `look.txt`. Our windows are see-through and draw their own corners, line and shadow. Under another window manager that needs X11 and a compositor; without one the corners are square and the line stays. The GTK theme gets the same values, which also round the title bars that the window manager of Mint draws and put the line around these windows. Their lower corners stay square, because a theme cannot cut what an app draws. Our own window manager cuts the corners of every window it puts a header on, on the graphics card. Apps that draw their own bar keep their own corners.

The system has a size for the text of all apps too, on **Fonts** and **Accessibility**. On X11 it is already part of the scale of the screen, so asking for larger text in both places gives the larger of the two, not one on top of the other. In our own window manager the system's size does not reach our windows, and only ours counts.

## Sharp screens

The bar, Start, the panels, menus, a dragged icon and Settings are tried at 100, 125, 150 and 200 % in the test box. X11 has one scale for all displays, so two displays cannot differ there. Two displays of different scale in our own window manager have not been tried.

## Night light

Under Cinnamon and GNOME the service of the desktop does it, and **Settings → Display** changes its settings. Two services never fight, so ours stays out of the way there.

In our own session and on Windows, **Settings → Display** and the switch in the quick settings do it: from sunset to sunrise or between two times, with a warmth in kelvin. The change takes 30 minutes by the schedule and one second after a switch. **Off until tomorrow** leaves one night out. Sunset follows from the city of the time zone, so no location is asked for. A zone without a city there uses 18:00 to 06:00.

The tint goes on top of the gamma table the display had, so its color profile stays. The window manager puts it on the graphics card, not into the picture, so screenshots and recordings stay as they were. A window manager that was killed leaves its tint behind. The next start takes it off where the display had a straight table; under a color profile it cannot tell. It also offers `wlr-gamma-control-unstable-v1`: a tool such as `wlsunset` wins for a display while it holds it. A display without a gamma table, such as the one of many virtual computers, says that it cannot.

On Windows the gamma ramp of each display is used, which Microsoft calls limited. The warmest choice there is 3400 K. A display that shows HDR is left alone, and so is everything while the night light of Windows is on. Whether that is on is read from a registry value that is not documented. None of this has been tried on a real Windows computer. macOS has its own night light and nothing is done there.

## Mouse pointer and sounds

Both are made by code (`pictures/src/pointer.rs` and `src/sounds/make.rs`), both are off until chosen, and turning them off brings back what was there before.

**Settings → Themes → Mouse pointer** has a dark and a light one in 22 forms. The ring that turns while something works has the accent color, and the pointer is written again when the accent changes. On Linux it is a theme in `~/.icons`, with every size up to 96 pixels. The older apps in our own session read it at the start of the session, so they change after the next sign-in. On Windows it is a set of `.cur` and `.ani` files that the registry names.

**Settings → Sound → Soft sounds** has twelve short sounds, and eight of them can be heard before choosing. On Linux they are a sound theme in `~/.local/share/sounds/Wiz`, which apps ask by name. Cinnamon names a file for each of its own events, so those are changed as well; which events make a sound stays as it was. Where the taskbar shows the notifications of apps, it plays their sound too, and keeps quiet in quiet mode or when the app asks for no sound. In our own session the volume keys and signing in have a sound. On Windows the registry names a file for each event.

The pointer and the sounds of Windows were built and the files loaded on a Windows machine, but nobody has used them there yet.

## Our own pictures

**Settings → Desktop → Our pictures** has ten pictures that are drawn by code: Silk, Dunes, Aurora, Paper, Lake, Contours, Glass, Orbit, Folds and Rain. One click puts one on every display. Each is drawn at the size and shape of its display, on a thread, and has a dark and a light version, so **Light by day** changes it with the colors. The colors come from the palette and accent in use. High contrast draws the same picture, only calmer. With **accent color from the picture** on, these pictures leave the accent as it was, because they take their own colors from it.

A saved look and `wallpaper.json` hold only the name. A name that is not known is Silk. With nothing chosen the desktop is as before. The card is there where the desktop is ours to draw. On Windows it is under **Wallpaper** and belongs to the separate desktop. That part compiles and has not been tried.

`cargo test -- --ignored contact_sheet` writes all twenty into `target/our-pictures.png`.

## A video as background

Under **Settings → Desktop**, **A video** plays a file without sound, in a loop, behind the icons and widgets, cut to fill each display. It is drawn at up to 1280×720 and 24 pictures a second, or 5 without a graphics card. It stands still while windows cover the desktop, while something is in full screen, on battery (a switch, on from the start), in power saving, while the screen is off or locked and with animations turned off. In our own session the window manager tells when the screen is dark. When the file is gone or cannot be played, the picture from before comes back.

It needs `gst-launch-1.0` and the GStreamer parts for the kind of video. The page says what is missing and offers to install it.

## Desktop widgets

Right-click the desktop and choose the widgets to edit, or use **Settings → Desktop → Edit widgets**. There are clock, storage space, system load, calendar, notes, world clock, network, player, tasks, photos and weather, in three sizes. Their places are saved in `widgets.json` in the settings folder.

- **Player** shows what a media player says over the session bus. A cover is read from a file on this computer, never from the internet.
- **Tasks** are saved in `tasks.json`, beside the notes.
- **Photos** shows one folder's pictures in turn. Choosing a folder needs `zenity`.
- **Weather** sends nothing before you say yes. Then the coordinates of the city you chose, cut to two decimals, go to the Norwegian weather service, met.no, about once an hour and never more often than every 30 minutes. It uses `curl`, or `wget` where there is no `curl`. **Settings → Privacy** turns it off and removes the place and the fetched data.

## Actions by name

`shellwiz --do <name>` does what the taskbar can do, for example `shellwiz --do mute` or `shellwiz --do snap-left`. `shellwiz --help` lists the names. The same actions are under **Settings → Shortcuts → Add a shortcut**, and the search in Start finds them along with the settings pages.

Signing out, restarting and shutting down have to be picked in the search results. Typing and Enter alone never do it.

The arrow to the right on an app in search shows what else can be done with it. **Uninstall** opens the Apps page at that app with its question. There is no way to open an app as administrator there: on Linux an app asks for the password itself when it needs to.

Ctrl+Shift+Esc opens TaskWiz, or the task manager of the system, unless a shortcut in KeyWiz or another program has these keys.

## Open and save windows of other apps

FileWiz can be the window in which other apps open and save files. It is off until **Use our open and save window in other apps** is turned on under **Settings → Apps → Default apps**. In our own session it is on. It takes effect after the next sign-in, because the desktop portal reads its settings when it starts.

The window can open one file, several or a folder, save one file and save several into a folder. It shows the kinds of files and the extra choices that the app asked for, asks before a file is replaced and refuses a name that cannot be saved. It starts in the folder the app asked for, else the one used last for that app, else Documents. The taskbar answers `org.freedesktop.impl.portal.FileChooser` as `org.freedesktop.impl.portal.desktop.wiz` and starts each window as a process of its own (`--open-save`). Text from the app is only shown, without control characters and with limited length, and a filter is only matched against names.

The switch writes into your own folders:

- one line in `~/.config/xdg-desktop-portal/<desktop>-portals.conf`, keeping every other choice. A file that did not exist starts as a copy of the one that was in force.
- `~/.local/share/dbus-1/services/org.freedesktop.impl.portal.desktop.wiz.service`, so that apps still get the window they had before when no taskbar runs
- `~/.local/share/xdg-desktop-portal/portals/wiz.portal`, which only `xdg-desktop-portal` 1.21 and later reads

Turning it off takes these away again and puts back the line that was there. The second file goes at the next start of the taskbar, because the portal that runs still asks for this window until you sign out.

Older portals, as in Linux Mint 22, read `.portal` files only from the system folder. There the installed package brings `/usr/share/xdg-desktop-portal/portals/wiz.portal`, and a copy built from source shows a sentence in place of the switch.

What does not work yet:

- Only apps that ask the portal show the window. Flatpak and Snap apps do. A GTK app outside of them does when it is started with `GTK_USE_PORTAL=1` and uses the native file dialog, and Firefox with `widget.use-xdg-desktop-portal.file-picker` set to 1. Apps with a dialog of their own, such as the text editor of Linux Mint, keep it.
- On X11 the window belongs to the window of the app. For a Wayland app (`wayland:` handles) it is a window on its own, because the window library offers no `xdg-foreign`.

Windows and macOS apps use the window of the system.

## Screenshots

`screenshot`, `screenshot-area`, `screenshot-window`, `screenshot-page`, `screenshot-screen`, `copy-text` and `pick-color` are actions. In our own session Print opens the picker, Shift+Print chooses an area and Alt+Print takes the window in use, and the shortcuts under **Settings → Shortcuts → Screenshots** are followed. Other desktops keep these keys.

In the picker A, W and S choose area, window or screen, arrows move the area and Shift+arrows resize it, Ctrl makes the steps small, P adds the pointer, L takes the whole page, D sets a delay, Enter takes it and Escape leaves. Saved pictures go to `Screenshots` in the folder for pictures and never replace a file.

`copy-text` opens the picker and then a window with the words it found, already copied. The editor has the same as **Read words** (R), and leaves out what is covered there. It uses [Tesseract](https://github.com/tesseract-ocr/tesseract), which runs on the computer and gets the picture through a pipe. When it is missing, the window offers to install it through PackageKit, with the language of the person and English. The list in the window reads again in another language. Look the words over, because signs and small letters can be mixed up.

For a whole page, the window is scrolled to its end with the mouse wheel and the pictures are joined where they show the same rows. It starts where the page stands, so go to its top first. Moving the mouse ends it early and keeps what is there. A header or a footer of the window that stays in its place is in the picture once. It ends at 16,000 rows, and where a page changes so much that two pictures have nothing in common. Pages that move sideways or that follow the pointer do not fit together. On Wayland desktops other than our own session it does not work, because no program may turn the wheel there.

Each window is a process of its own, started with `--shot`. So is the one that keeps a copied picture or color on the clipboard until something else is copied. On X11 the picture comes from the X server, and the pointer in it is a drawn arrow. Our own window manager writes it to a file in the runtime folder that only the person can read, and refuses while the screen is locked. A picture larger than about 16 MB as PNG cannot be copied yet.

## Recording the screen

`record` is an action, and a second one ends the recording. In our own session Super+Shift+R does the same. It opens the picker with **Video** chosen; V goes between picture and video, O turns the sound of the computer on, M the microphone and P the pointer. Sound and microphone are off at first, and everything but the microphone is remembered. A count of three follows, which Enter skips and Escape ends.

While it records, every taskbar shows the time that passed. A click there ends it, and so does the same action. A thin frame stands just outside a recorded area or window. The video is WebM with VP8 and Opus (or Vorbis), 15 pictures a second, in `Recordings` in the folder for videos, named after date and time and never over a file. Afterwards it can be opened, shown in its folder or moved to the Trash.

It ends by itself, with a whole file and a sentence that says why, when less than 1 GB is free, the screen or a recorded window changes its size, the screen is locked, the computer goes to sleep or shuts down, or the person signs out. On other desktops the lock is heard from their screen saver, so the first moment of a lock screen can be in the video.

It needs `gst-launch-1.0`, `gst-inspect-1.0` and the GStreamer parts for VP8, WebM, sound and, on X11, `ximagesrc`. The window says what is missing and does nothing else. On X11 a window is recorded by itself. In our own window manager its place on the screen is recorded and followed, so what lies over it is in the video.

The taskbar starts the recorder as its child, and the recorder starts GStreamer as its own. Each gets a signal from the kernel when its parent is gone, so nothing keeps recording after a crash. A lock in the runtime folder lets only one record.

## Clipboard history

`clipboard` is an action. It opens a panel with the last 50 texts and pictures that were copied, for 24 hours. It is off until you turn it on in the panel or under **Settings → Privacy**, and then nothing is read. In the session with our own window manager **Super+V** opens it, unless you gave those keys to something else. Elsewhere, set a shortcut for it under **Settings → Shortcuts → Add a shortcut**.

Type to filter. Up, Down and Enter choose an entry, which puts it on the clipboard, Ctrl+P pins it, Delete removes it and Escape leaves. It does not paste into the app for you. Pinned entries are saved in `clipboard-pins` in the settings folder, which only your account can read. Everything else stays in memory.

Left out are passwords that the app marks as secret, files copied in a file manager, texts above 1 MB, pictures above 8 MB and what is copied while the screen is locked. Copies from Wayland and X11 apps are listed, and a chosen entry can be pasted into both kinds.

In the session with our own window manager, the window manager shows the clipboard to the taskbar alone, through `ext-data-control`. Other programs are not offered it: only a program on the private link between the two gets it. It hands an X11 copy on without the marks of a password, and with stray bytes ahead of anything large, so the taskbar asks an X11 program itself. A Wayland app that pastes something large straight from an X11 program still gets it broken. Choosing it in the list first pastes it whole.

## Emoji and symbols

`emoji` is an action. It opens a panel with emoji and a short list of signs: arrows, currency, math, quotes and dashes, Greek letters, fractions and letters with accents. In the session with our own window manager **Super+.** or **Super+;** opens it, unless you gave those keys to something else. Elsewhere, set a shortcut under **Settings → Shortcuts → Add a shortcut**.

Type to search. The arrows move in the grid, Enter chooses, Tab goes to the groups and Escape clears the search and then closes. Shift+Enter or Shift+click keeps the panel open. A right click or a long press on a person or a hand shows the skin tones, and the chosen one is used for all of them. The last 32 signs and the tone are kept in `emoji.json` in the settings folder. **Clear used last** empties the list, in the panel and under **Settings → Keyboard**.

The pictures come from the color emoji font that fontconfig names (`fc-match emoji:color=true`), read from its `CBDT` or `sbix` tables. An emoji that the font has no picture of is left out. Fonts with only `COLR` are not supported: then the panel shows the plain signs that the panel's own fonts have, and says so.

How the sign gets into the app:

- On X11 the panel gives the keyboard back to the window that had it. A key without any symbol gets the sign for a moment, is pressed through XTEST and is emptied again, also when something fails.
- In our own window manager an app that takes text (`text-input-v3`) is handed it as text. For other apps, X11 apps among them, the sign is put on the clipboard and the panel says so.
- On other Wayland desktops it is put on the clipboard.

Nothing is typed while the screen is locked, and never into a window of the shell itself, which may show a password field: the sign is copied instead. Windows and macOS have panels of their own (Windows key and period, or Control, Command and Space), so ours is not offered there.

## Short codes

**Settings → Shortcuts → Short codes** keeps codes such as `;mail` and the text each becomes. Typing a code in another app replaces it at once. `{date}`, `{time}`, `{clipboard}` and `{cursor}` are filled in, a text has at most 2,000 characters, and a code has 2 to 32 characters without spaces. A code that would be replaced before a longer one is finished cannot be saved. With no codes, or with **Replace codes** off, nothing listens. The codes are saved in `short-codes.json` in the settings folder, which only your account can read.

What is typed is kept in memory only, never more characters than the longest code, and is overwritten when another window comes into use, on a click, on an arrow, Home, End, Enter, Escape, Tab, Delete or a shortcut, after five seconds without a key, after a key was held long enough to repeat, when the screen locks and when codes are turned off. There can be 200 codes.

- On X11 the taskbar reads raw XInput2 key events on a connection of its own. It asks the accessibility service whether a password field has the keyboard. When nothing answers, the list of apps decides. When the app answers but is too large to search in 0.4 seconds, and no field with the keyboard was found, the code stays. It also stays while another program holds the keyboard, which it asks by taking the keyboard for a moment. It takes the code back with Backspace and types the text through XTEST, as emoji are typed, also the line breaks, which are Enter. The keys it borrows for that are given back once the app has answered a `_NET_WM_PING`, which it does after it has read them. It never types through the clipboard.
- In our own window manager the codes are matched and replaced by the window manager, which never tells the shell what was typed. It only replaces in an app that takes text (`text-input-v3`) and only when the field does not call itself a password, hidden, sensitive or a terminal. It waits until the app says that the code is right before the cursor, and then lets the app put the text in its place in one step. An app that does not tell what is before the cursor keeps the code, and so do X11 apps in that session.
- Other Wayland desktops keep the keys of their apps to themselves, so there are no codes there.

Codes stay off in terminals, password managers and remote desktops from the start, by the name of the app, and in the shell's own windows. The list can be changed. A dead key makes the usual accented letters. After the compose key nothing matches until the next space. Keys pressed on the on-screen keyboard never make a code, because each of them is also a click.

## Touch and the on-screen keyboard

`on-screen-keyboard` is an action, and **Settings → Mouse & touchpad → Touch** can put a button for it on the taskbar and make the keys a small window that can be dragged. The keys follow the keyboard layout in use. On X11 they are pressed through XTEST. In our own window manager the taskbar asks the window manager to press them. On other Wayland desktops there is no on-screen keyboard.

**Larger targets** raises buttons and rows to 40 points, the same room as **Roomy**, and gives scroll handles that length. **After a touch** does so while the last input came from a finger, separately in each window of ours, and goes back when the mouse moves. It does not change the chosen text size or room. Holding a finger down opens the menu of the right mouse button. Window headers are not affected.

The card is shown on a computer with a touch screen, and when search asks for one of its rows.

In our own window manager fingers reach the apps as touch. On the header of a window a finger does what the pointer does, and held there it opens the menu of the window. With **Open the keyboard at a touched text field** the keys open for apps that tell which field is written in (`text-input-v3`). That is off until somebody turns it on. X11 apps do not tell, and on X11 desktops it is not offered.

**Settings → Gestures → From the edges** chooses what a finger starts that is drawn in from an edge: from the left all open windows, from the right the notifications (upper half) or quick settings (lower half), from the bottom Start. A hidden taskbar comes back first. From the top, a full-screen app shows its title bar. A mark grows with the finger, and letting go before halfway does nothing. A full-screen app gets the first swipe itself, and the one after it within 3 seconds is the desktop's. A finger that goes along an edge, or only taps it, stays with the app. Nothing happens on the lock screen.

`tests/vm/run.sh fingers` tries this with a made-up touch screen. No real touch screen has been tried. Turned screens are not taken into account: a finger counts as if the screen were not turned.

## Clean up

**Settings → Storage → Clean up** looks for temporary files only after **Look for files**. It covers preview pictures, the copies of web pages of Firefox, Chrome, Chromium, Brave and Edge (never a profile, cookies, history or sessions), a fixed list of folders in the cache folder, things that have been in the Trash for more than 30 days and logs older than 30 days. Files that changed in the last seven days stay, and so do links, special files, files with more than one name, files that are open and everything on another drive or outside the home folder. A running app keeps its files.

Every file can be seen first. Cleaned up files are renamed into `~/.local/share/ShellWiz/cleaned`, never copied, with a list of where each one was. That list is written before the first file moves. They can be brought back for 30 days, one by one or all of one time, and something new at the old place stays. Then the taskbar deletes them; it looks once a day. Things from the Trash are deleted at once, which the question says.

## Look at pictures and PDF

`shellwiz --view <file>` opens a picture or a PDF in a window of its own. The arrow keys go to the others in the folder, the plus and minus keys zoom, R turns, F fills the screen, and Page Down goes to the next page of a PDF. In the file window, Ctrl+Enter opens the chosen file this way. To use it for every picture, choose **Viewer** under **Settings → Apps → Default apps**.

## The same header everywhere

Settings, FileWiz and KeyWiz draw their own header from `wiz-ui`, so it is the same on Windows, Linux and macOS.

Other Linux apps get an ordinary GTK theme with the same height, colors and buttons. It follows the chosen Wiz theme. Turn it off under **Settings → Themes**, and the theme from before returns. The theme cannot place the app icon and the name on the left. That needs our own window manager.

Browsers and editors draw a bar of their own. **Settings → Themes → Apps with a title bar of their own** lists Firefox, Chrome, Chromium, Brave, Edge, Visual Studio Code, VSCodium and Cursor when they are installed, also from Flatpak or snap. It writes the setting that the app itself has for this: `browser.tabs.inTitlebar`, `browser.custom_chrome_frame` or `window.titleBarStyle`, for every profile. **The app decides** takes it out again. A browser has to be closed for this, because it writes its settings when it closes. No other byte of the file changes, and a file that cannot be understood is left alone. Other apps with their own bar keep it.

Our own session also asks Qt apps to read our colors from a `kdeglobals` in a folder of its own, and on Cinnamon and GNOME the same switch does it through a few lines in `~/.xprofile`, from the next X11 sign-in on; what you set yourself (`QT_QPA_PLATFORMTHEME`, your own `kdeglobals`) wins. Where Qt's own GTK part is installed, as on Mint and Ubuntu, it goes first: from Qt 6.5 it follows our GTK theme, while Qt 5 and Qt 6 up to 6.4 keep their own colors there. Qt apps read a change of colors when they start again. At the end of our own session, services are told to forget these settings. Their title bar is the one every other app gets.

On Windows and macOS, other apps keep the header their system gives them.

## Keyboard and screen reader

**Super+B** puts the keyboard on the taskbar in the session with our own window manager. Elsewhere, set a shortcut for the action `taskbar`. Escape gives the keyboard back to the window that had it.

**Super+Shift+B** puts it on the desktop, and elsewhere the action `desktop` does. Open windows are put away first, as with Show desktop, and Escape brings them back.

| Keys | What they do |
| --- | --- |
| Tab, Shift+Tab | Go through the controls in the order they are read |
| Arrows | Move along the taskbar, in grids, lists and the days of the calendar |
| Enter, Space | Press the control |
| Shift+F10, the menu key | What the right mouse button does: the menu of an app, of the desktop or of an icon |
| Ctrl+arrows | Move a pinned app on the taskbar or in Start, an icon on the desktop, or a widget while editing |
| Escape | Closes what is on top. A panel that was opened from the taskbar gives the keyboard back to its button |

Tab does not yet jump from group to group, it goes through every control.

Controls have names for a screen reader, and a panel says its title, search says how many results there are, and a pop-up is read once. Every window can be read, also Settings, the window switcher and the menu of a window header. The library that draws them gives only the first window to a screen reader, so we use a changed copy of it, see [third-party/README.md](../third-party/README.md).

Nobody has listened to any of this with a screen reader yet. How it sounds, the order in which things are read and whether a message interrupts at the right time are still open.

## Test without touching your desktop

`tests/box/run.sh <case>` opens the desktop on a private screen with made-up devices, clicks through it and saves pictures. See [tests/box](../tests/box/README.md).

## Where a new thing goes

[How a page is made](design.md) has the rules for layout, controls, words, colors and movement.

| New | File |
| --- | --- |
| Settings page | One file in `src/pages` with a `PAGE`, and its place in the list in `src/pages.rs`. What talks to the system goes in `src/linux/pages` |
| Option of the taskbar, Start or the desktop | One line in `src/model/options.rs` |
| Action for shortcuts, search and the command line | One entry in `src/commands.rs` |
| Desktop picture | One function in `pictures/src` and its name in `Kind`. That folder is built for speed in every build |

## What is missing on Linux

- Dragging files out of the desktop into other apps on Wayland. On X11 they are copied, and nothing leaves the desktop
- Keeping KeyWiz shortcuts after ShellWiz is closed

Lock, sleep, restart and shut down have not been tried on a real sign-in. The same goes for changes on real printers, firewalls, backups and accounts, several displays, NVIDIA cards, docks and waking from sleep. Alarms and events were tried only with a made-up sound player, calendar service and files. The settings pages were tested with made-up services in the test box.

## Plan

The [roadmap](roadmap.md) lists every feature with the test that proves it is done. These notes explain the parts that differ most between the systems.

### Lock screen and security keys

[LoginWiz](https://github.com/BatchRouter/LoginWiz) holds the lock screen and the sign-in screen. ShellWiz ships one fixed version of the lock screen. The sign-in screen has its own package there. What a program may replace differs a lot, and the [plan of LoginWiz](https://github.com/BatchRouter/LoginWiz/blob/dev/docs/plan.md) has the details.

| | Lock screen | Sign-in screen | Security key such as a YubiKey |
| --- | --- | --- | --- |
| Linux | Our own | Our own, started by an existing login service | Yes, through `pam-u2f` |
| Windows | One more way to unlock on the screen of Windows, through a credential provider | The same credential provider | [Yubico Login](https://www.yubico.com/yubico-login-for-windows/) for local accounts; Windows Hello or a smart card for work accounts |
| macOS | Limited. To be tried on a real Mac | Can be replaced with an authorization plug-in | YubiKey as a smart card |

Rules for the Linux lock screen:

- It is a separate small program. If it crashes, the screen stays locked and it starts again.
- Passwords are checked only by the system (PAM). They are never stored or logged.
- Until it has passed an independent review, the Cinnamon lock screen stays the default.

Rules for security keys:

- The password keeps working. A key is first an extra way in, never the only one.
- Settings asks for two keys or a password as a backup before it can make a key required.
- Setup tests the new sign-in while the old one still works, and can undo it.
- Fingerprint readers use the same page, through `fprintd`.

### Wayland and our own window manager

`window-manager/` holds `wiz-windows`, a window manager and Wayland server in Rust. It is built on [Smithay](https://github.com/Smithay/smithay). The other candidate was [labwc](https://labwc.github.io/), an existing window manager.

| | Smithay | labwc |
| --- | --- | --- |
| Header of other apps | The same drawing code as in our apps, so it always matches | Its own drawing. A theme sets the height, the colors and the buttons |
| Old X11 apps | Through Xwayland, connected by us | Through Xwayland |
| Alt+Tab, overview, snap layouts, live pictures | Drawn by ShellWiz. The two programs talk over a private socket | Its own menus, or what the public Wayland protocols allow |
| Work | All of it is ours: input, displays, sleep and wake | Mostly configuration |

The header decided it. The bar of a text editor has to look and behave like the bar of a Wiz app, and only our own code can do that.

How the parts fit:

- `wiz-windows -- shellwiz --session` is the session. The window manager starts the shell and starts it again when it stops. Open apps stay.
- `window-manager/src/messages.rs` lists everything the two say to each other. The shell reads the same file. The socket is in `XDG_RUNTIME_DIR`, which only the signed-in user can open.
- **Settings → Windows & workspaces** decides what a double, middle or right click on a header does, whether the pointer picks the window, which key drags a window from anywhere (the right button changes its size), how close windows stick to each other, and where new ones open. Only choices that this window manager follows are shown.
- **Settings → Gestures** chooses what three and four fingers on the touchpad start. Up shows all open windows and down shows the desktop until somebody changes it. To the side they change the workspace. The window manager sees the fingers and tells the shell which way they went.
- **Always open like this** in the menu of a window or of an app in the taskbar keeps its place, size, display, workspace and look for the next time the app opens. **Forget how it opens** takes that back.
- **Save the open windows as a set** in search, or **Settings → Windows & workspaces**, keeps which windows are open and where. Choosing the set in search moves the windows that are open and starts the apps that are not. Workspaces are kept on every Linux desktop that has them. See-through windows and staying on top are kept only with our own window manager.
- A question or a dialog opens over the window it belongs to.
- Shortcuts come from **Settings → Shortcuts**. The shell reads them and tells the window manager, which hands every press back. Special keys for volume, brightness and music work without being chosen, and a small bar shows what they changed. While the screen is locked, only those keys and the power button work. The power button asks first, unless **Settings → Power & sleep** says otherwise.
- `wiz-windows --window 1280x800` runs it in a window, for trying a change.
- Other shells and tools can use the usual protocols for window lists, screenshots and gamma tables.

`tests/vm/run.sh screen` starts it on a small virtual computer with its own screen, keyboard and mouse, `tests/vm/run.sh lock` locks that computer, `tests/vm/run.sh night` reads the gamma table back from the virtual display of the kernel (`night_none` tries a display without one), and `tests/vm/run.sh sign_in` signs in there through the login service greetd. GitHub does this for every change and keeps the pictures for three days. It has not run on a real graphics card as a session yet, so the X11 session stays the default.

The shell hands over what is chosen about the keyboard, the mouse, the touchpad and animations (`src/linux/input_settings.rs`), at the start and after every change. Until then, and on the sign-in screen, the keyboard layout of the system counts. Super+Space goes to the next layout. Three or four fingers on a touchpad go to the next workspace, and pinching belongs to the app.

`tests/vm/run.sh touchpad` tries that with a made-up touchpad.

Not done: screen sharing, input methods for Chinese and Japanese, a layout for each window and drawing tablets. Several displays and sharp displays are only covered by unit tests.

`wiz-lock` from LoginWiz is the lock screen of this session. `packaging/linux/loginwiz.sh` gets the version that belongs to this one. It is off until you turn it on under **Settings → Lock screen**, because nobody outside the project has reviewed it yet. The window manager starts it with Super+L, after the idle time, when the login service asks for it (`loginctl lock-session`), and before the computer sleeps. The computer waits with sleeping until no app can be seen. If the lock screen stops, it is started again, and the screen stays locked in between. Only the program that the window manager started itself can lock and unlock. The password goes only to PAM, with the rules in `/etc/pam.d/wiz-lock`. It shows a blurred copy of your background, which you can turn off under **Settings → Desktop**. It also shows the song that plays, with its buttons, and which apps sent something since the screen was locked. The text of a message stays hidden until you allow it under **Settings → Lock screen**, where both can be turned off too.

### macOS

macOS can have the taskbar, Start and Settings, but not a full desktop. Apple does not let another program replace the Dock or window management. Users must allow Accessibility access, and Screen Recording for window titles. It needs work on a real Mac.

### Packages

The `.deb` is the main package on Linux, because an entry on the login screen needs an installed file. The ExeWiz file starts the taskbar on the current desktop without installing, and can carry the Windows build in the same file later. The `.rpm` for Fedora and the package for Arch are made from the `.deb` by `packaging/linux/others.sh`, so all three hold the same files. Only the rule for unlocking differs, because these systems keep the way to sign in under another name.

`tests/packages/run.sh <folder>` installs each of them in a container of Ubuntu 24.04, Debian 13, Fedora or Arch, looks for missing libraries, opens the preview window, removes the package and fails when one of its files or folders stays. It needs Docker, and GitHub runs it for every change. A container has no login screen, so signing in to the two sessions is not tried with the installed packages.
