# ShellWiz on Linux and macOS

ShellWiz is one codebase. Start, search, themes, Settings, the calendar and every panel are shared. Each system adds a small layer for windows, apps, sound, network and power. On Linux that layer is `src/linux`, chosen at compile time.

Status: preview. It runs on Linux Mint 22.3 (X11). There is no release yet.

## Two ways to run it

| Mode | How to start | What you get |
| --- | --- | --- |
| Taskbar on your current desktop | Run `shellwiz` | The taskbar, Start and Settings on an X11 desktop. On Cinnamon it takes the place of the bottom panel and the Super key |
| ShellWiz session | Choose **ShellWiz** on the login screen | The whole desktop: wallpaper, taskbar, Start, tray, notifications and FileWiz |

On Cinnamon the panel and its menu key come back when you exit ShellWiz, also after a crash. No Cinnamon setting is changed. Other desktops keep their panel, so move it away from the bottom edge first.

Your usual desktop stays on the login screen, so you can always go back to it.

The session uses parts of the Cinnamon project that Mint, Ubuntu and Debian already carry: Muffin for windows, `cinnamon-session` for sign-in and sign-out, its settings services and its lock screen. ShellWiz does not write its own window manager. If the taskbar stops, the session starts it again and open apps keep running.

## Build and install

You need stable Rust on x64 Linux.

```sh
cargo build --release --locked
packaging/linux/deb.sh target/release/shellwiz package
sudo apt install ./package/shellwiz_*.deb
```

Remove it with `sudo apt remove shellwiz`.

To try only the taskbar without installing, run `packaging/linux/ewz.sh target/release/shellwiz package` with [ExeWiz](https://batchrouter.github.io/ExeWiz/) installed and open the file it makes.

## Change the code while you use it

```bash
scripts/live.sh
```

This starts ShellWiz on your current desktop and watches `src`, `assets` and the Cargo files. When you save a change, it builds in the background and replaces the running version. The first build takes several minutes. Open apps keep running. An open Settings window opens again after an update, and other open panels close.

If a change does not build, the running version stays and a notification shows the first error. If the new version stops within three seconds, the last working one comes back. **Exit ShellWiz** or Ctrl+C ends live mode and brings the Cinnamon panel back.

Live mode only watches this repository. The shared header, the file browser and KeyWiz are separate repositories, so a change there needs a new pinned version first.

## The same header everywhere

Settings, FileWiz and KeyWiz draw their own window header from `wiz-ui`, so it is the same on Windows, Linux and macOS and follows the Wiz theme.

Other Linux apps get a matching GTK theme inside the ShellWiz session. It takes the colors of the chosen Wiz theme when you sign in. Other desktops keep their own theme. On Windows and macOS, other apps keep the headers their system gives them.

## What is missing on Linux

- Tray icons of older apps that use XEmbed
- The network icon shows neither the signal strength nor a cable
- The default sound output cannot be changed in the mixer
- Do not disturb is off again after sign-in
- FileWiz has no progress for long copies and no view of the Trash
- Light themes. Every Wiz theme is dark today

Lock, Sleep, Restart and Shut down call the system services, but they have not been tried on a real sign-in yet. Neither have several displays, NVIDIA cards, docks or waking from sleep.

## Plan

### 1. Settings as the control panel

Settings already has pages for themes, the taskbar, sound, network, display, mouse, keyboard, accessibility, power and storage. The goal is that people never need the old system settings for normal tasks. One page looks the same on every system, and hides what a system cannot do.

| Page to add | Windows | Linux | macOS |
| --- | --- | --- | --- |
| Bluetooth | Bluetooth API | BlueZ | IOBluetooth, limited |
| Apps: defaults, startup, uninstall | Registry and package API | XDG files, `apt`, Flatpak | Login items; the rest opens System Settings |
| Notifications | Windows settings | ShellWiz's own | Opens System Settings |
| Date, time, language and region | Windows settings API | `timedated`, `localed` | Opens System Settings |
| Users and sign-in, security keys | Opens Windows Settings | AccountsService, PAM | Opens System Settings |
| Updates | Windows Update API | PackageKit, `fwupd` | Opens System Settings |
| Printers | Print spooler | CUPS | CUPS |
| VPN and proxy | Windows networking | NetworkManager | Opens System Settings |
| Firewall and privacy | Opens Windows Security | `ufw` or `firewalld`, portals | Opens System Settings |
| Backup | File History | Timeshift, Déjà Dup | Opens Time Machine |

Start with Bluetooth, apps, notifications and date and time. They matter daily and need no administrator rights in most cases. Changes that do need them go through the system's own password prompt.

### 2. Lock screen and security keys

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

### 3. Wayland

X11 comes first because Muffin on Mint runs there today. Next is a session on [labwc](https://labwc.github.io/), an existing window manager for Wayland, for Ubuntu 26.04, Mint 27, Fedora and Arch. Tests with a small prototype showed that reserving the taskbar's space, listing windows, minimizing and snapping work there. The library ShellWiz uses for windows cannot create a Wayland taskbar yet, so this needs a small window host of its own. Everything above it stays shared.

### 4. macOS

macOS can have the taskbar, Start and Settings, but not a full desktop. Apple does not let another program replace the Dock, the sign-in screen or window management. Users must allow Accessibility access, and Screen Recording for window titles. It needs work on a real Mac.

### 5. Packages

The `.deb` is the main package on Linux, because an entry on the login screen needs an installed file. The ExeWiz file starts the taskbar on the current desktop without installing, and can carry the Windows build in the same file later. An `.rpm` and an Arch package follow with the Wayland session.
