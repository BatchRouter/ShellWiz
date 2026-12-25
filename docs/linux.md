# ShellWiz on Linux and macOS

ShellWiz is one codebase. Start, search, themes, Settings, the calendar and every panel are shared. Each system adds a small layer for windows, apps, sound, network and power. On Linux that layer is `src/linux`, chosen at compile time.

Status: preview. It runs on Linux Mint 22.3 (X11). There is no release yet.

## Two ways to run it

| Mode | How to start | What you get |
| --- | --- | --- |
| Taskbar on your current desktop | Run `shellwiz` | The taskbar, Start and Settings on an X11 desktop. On Cinnamon it takes the place of the bottom panel and the Super key |
| ShellWiz session | Choose **ShellWiz** on the login screen | The whole desktop: wallpaper, taskbar, Start, tray, notifications and FileWiz |

On Cinnamon the panel and its menu key come back when you exit, also after a crash. The desktop layer shows your wallpaper, icons and widgets. Turn it off under **Settings → Desktop**, and the desktop from before returns. Other desktops keep their panel, so move it away from the bottom edge first.

Your usual desktop stays on the login screen, so you can always go back to it.

The session uses parts of the Cinnamon project that Mint, Ubuntu and Debian already carry: Muffin for windows, `cinnamon-session` for sign-in and sign-out, its settings services and its lock screen. ShellWiz does not write its own window manager. If the taskbar stops, the session starts it again and open apps keep running.

## Build and install

You need stable Rust on x64 Linux.

```sh
cargo build --release --locked
packaging/linux/deb.sh target/release/shellwiz package
sudo apt install ./package/shellwiz_*.deb
```

Other Linux apps may be using the ShellWiz theme. Turn it off under **Settings → Themes** first, so the theme from before returns. Then remove ShellWiz with `sudo apt remove shellwiz`.

ShellWiz writes its log to `~/.local/state/ShellWiz/ShellWiz.log`. Only your account can read it.

To try only the taskbar without installing, run `packaging/linux/ewz.sh target/release/shellwiz package` with [ExeWiz](https://batchrouter.github.io/ExeWiz/) installed and open the file it makes.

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
| Connections | Network, Bluetooth, VPN & proxy, Firewall |
| Devices | Display, Sound, Mouse & touchpad, Gestures, Keyboard, Printers |
| Look | Themes, Fonts, Desktop, Taskbar, Icons |
| Apps and windows | Apps, Notifications, Windows & workspaces, Shortcuts |
| People and privacy | Accounts, Lock screen, Sign-in screen, Privacy |
| System | Language & region, Date & time, Accessibility, Power & sleep, Updates, Storage, Backup, About this PC |

Start and the search inside Settings find pages and single options, such as "night light", and show where they are. Start leaves out the settings windows of Cinnamon that a page replaces, and a pinned one opens our page. Those for applets, desklets, extensions and special devices stay in Start.

**More tools** still opens the system's own window for app sources, drivers, disks, restoring a snapshot, color profiles, drawing tablets, Thunderbolt and online accounts. The [roadmap](roadmap.md) lists the pages that replace them.

Pages that need administrator rights ask through the system's own password window. A refused password changes nothing, and each page shows the real value after a change.

## Actions by name

`shellwiz --do <name>` does what the taskbar can do, for example `shellwiz --do mute` or `shellwiz --do snap-left`. `shellwiz --help` lists the names. The same actions are under **Settings → Shortcuts → Add a shortcut**, and the search in Start finds them along with the settings pages.

Signing out, restarting and shutting down have to be picked in the search results. Typing and Enter alone never do it.

## The same header everywhere

Settings, FileWiz and KeyWiz draw their own header from `wiz-ui`, so it is the same on Windows, Linux and macOS.

Other Linux apps get an ordinary GTK theme with the same height, colors and buttons. It follows the chosen Wiz theme. Turn it off under **Settings → Themes**, and the theme from before returns. The theme cannot place the app icon and the name on the left. That needs a window manager of our own, which is in the roadmap. Browsers and other apps with their own bar keep it.

On Windows and macOS, other apps keep the header their system gives them.

## Test without touching your desktop

`tests/box/run.sh <case>` opens the desktop on a private screen with made-up devices, clicks through it and saves pictures. See [tests/box](../tests/box/README.md).

## Where a new thing goes

| New | File |
| --- | --- |
| Settings page | One file in `src/pages` with a `PAGE`, and its place in the list in `src/pages.rs`. What talks to the system goes in `src/linux/pages` |
| Option of the taskbar, Start or the desktop | One line in `src/model/options.rs` |
| Action for shortcuts, search and the command line | One entry in `src/commands.rs` |

## What is missing on Linux

- Tray icons of older apps that use XEmbed
- The network icon shows neither the signal strength nor a cable
- FileWiz has no progress for long copies and no view of the Trash
- Light themes. Every Wiz theme is dark today
- Dragging files out of the desktop into other apps
- Keeping KeyWiz shortcuts after ShellWiz is closed

Lock, sleep, restart and shut down have not been tried on a real sign-in. The same goes for changes on real printers, firewalls, backups and accounts, several displays, NVIDIA cards, docks and waking from sleep. The settings pages were tested with made-up services in the test box.

## Plan

The [roadmap](roadmap.md) lists every feature with the test that proves it is done. These notes explain the parts that differ most between the systems.

### Lock screen and security keys

What a shell may replace differs a lot.

| | Lock screen | Sign-in screen | Security key such as a YubiKey |
| --- | --- | --- | --- |
| Linux | ShellWiz can draw its own | A ShellWiz theme for the login manager; replacing it stays optional | Yes, through `pam-u2f` |
| Windows | Windows keeps it. ShellWiz can set the picture | Extra sign-in methods only, through a credential provider | [Yubico Login](https://www.yubico.com/yubico-login-for-windows/) for local accounts; Windows Hello or a smart card for work accounts |
| macOS | macOS keeps it | macOS keeps it | YubiKey as a smart card |

Rules for the Linux lock screen:

- It is a separate small program. If it crashes, the screen stays locked and it starts again.
- Passwords are checked only by the system (PAM). ShellWiz never stores or logs them.
- Until it has passed an independent review, the Cinnamon lock screen stays the default.

Rules for security keys:

- The password keeps working. A key is first an extra way in, never the only one.
- Settings asks for two keys or a password as a backup before it can make a key required.
- Setup tests the new sign-in while the old one still works, and can undo it.
- Fingerprint readers use the same page, through `fprintd`.

### Wayland and our own window manager

X11 comes first because Muffin on Mint runs there today. The next session needs a window manager that draws our header for every app that leaves its bar to the system. Two bases are possible:

- [Smithay](https://github.com/Smithay/smithay), a Rust library for window managers. The header can come from the same code as in our apps, and old X11 apps run through Xwayland. It is the larger job.
- [labwc](https://labwc.github.io/), an existing window manager. Its themes set the height, the buttons and the side of the name, but the bar stays its own drawing.

Item H-05 in the roadmap tries both before the choice.

### macOS

macOS can have the taskbar, Start and Settings, but not a full desktop. Apple does not let another program replace the Dock, the sign-in screen or window management. Users must allow Accessibility access, and Screen Recording for window titles. It needs work on a real Mac.

### Packages

The `.deb` is the main package on Linux, because an entry on the login screen needs an installed file. The ExeWiz file starts the taskbar on the current desktop without installing, and can carry the Windows build in the same file later. An `.rpm` and an Arch package follow with the Wayland session.
