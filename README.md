<p align="center"><img src=".github/wiz-mark.svg" width="96" height="96" alt=""></p>
<h1 align="center">ShellWiz</h1>
<p align="center">Replace the Windows taskbar on your existing desktop, or try ShellWiz as the desktop shell in a test account.</p>

## Install

**Windows 11 x64 · v0.1.22**

If ShellWiz is already running, right-click Start and choose **Exit taskbar** in Settings before updating. Download the [Windows ZIP](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/ShellWiz-windows-x64.zip). Check its SHA-256 digest against the matching entry in [SHA256SUMS](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/SHA256SUMS) before extracting it. Open ShellWizSetup.exe to install.

To try the taskbar in a separate window, open the [Windows preview (.ewz)](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/ShellWiz-Setup.ewz) with [ExeWiz](https://batchrouter.github.io/ExeWiz/). This preview leaves the Windows desktop and global shortcuts alone. For Linux x64, see the [preview packages](#linux-x64-preview).

<details>
<summary>Previous version 0.1.21 with its pinned ZIP checksum</summary>

```powershell
& {
    $ErrorActionPreference = 'Stop'
    $folder = (New-Item -ItemType Directory ('ShellWiz-v0.1.21-' + [guid]::NewGuid().ToString('N').Substring(0, 8))).FullName
    $zip = Join-Path $folder 'ShellWiz-windows-x64.zip'
    Invoke-WebRequest 'https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.21/ShellWiz-windows-x64.zip' -UseBasicParsing -OutFile $zip
    $expected = 'd08708f7dd161adb9bcad0f1cbd9259b2860b28d77ea1a298463c6bfc8baa90f'
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expected) { throw 'ZIP checksum mismatch' }
    Expand-Archive -LiteralPath $zip -DestinationPath $folder
    & (Join-Path $folder 'ShellWizSetup.exe')
}
```

</details>

Setup installs for your account. For a portable session, open ShellWiz.exe from the extracted folder. The ZIP also includes independent builds of [FileWiz](https://github.com/BatchRouter/FileWiz) and [KeyWiz](https://github.com/BatchRouter/KeyWiz). [Download ZIP](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/ShellWiz-windows-x64.zip) · [SHA-256 manifest](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/SHA256SUMS)

### Linux x64 preview

See the [Linux desktop and window manager notes](docs/releases/0.1.22.md#linux-desktop-and-window-manager) for dependency checks.

Choose one package for your system and check it against the [v0.1.22 checksums](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/SHA256SUMS). See [the Linux guide](docs/linux.md) before trying the desktop.

| Package | System |
| --- | --- |
| [shellwiz-linux-x64.deb](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/shellwiz-linux-x64.deb) | Ubuntu 24.04 or Debian 13 |
| [shellwiz-linux-x64.rpm](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/shellwiz-linux-x64.rpm) | Fedora |
| [shellwiz-linux-x64.pkg.tar.zst](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/shellwiz-linux-x64.pkg.tar.zst) | Arch Linux |

[Website](https://batchrouter.github.io/ShellWiz/) · [Downloads](https://github.com/BatchRouter/ShellWiz/releases) · [Docs](https://batchrouter.github.io/ShellWiz/#quick-start) · [Contribute](CONTRIBUTING.md)

![ShellWiz desktop with the Sky theme and the Themes page open](docs/themes.png)

<a id="try-it"></a>

## Quick start

1. Launch **ShellWiz** with Explorer running. ShellWiz hides each Windows taskbar after its replacement is ready. The Wiz taskbar follows **Settings → Personalization → Taskbar → Taskbar behaviors → Show my taskbar on all displays**. Your open apps, Alt+Tab, notifications and native snap layouts stay available.
2. Tap either **Windows key** to open Wiz Start and type to search. Tap again to close it. Clicking Start or pressing **Ctrl+Alt+Space** also works. Press Enter to open a result or Ctrl+Enter to pin it. Drag pins into the order you want.
3. Type to filter Start. Click **Apps**, **Settings**, **Windows**, **Places** or **Files**, or use Ctrl+Tab and Ctrl+Shift+Tab to change categories. Files appears when indexed search is available and enabled. Escape clears a search, backs out of All apps and then closes Start.
4. Right-click Start or empty taskbar space to open **Settings**. Under **Taskbar**, small drawings show each choice: Start at the taskbar or a launcher in the middle of the screen, with or without the Start button, and left or center alignment. The wallpaper and desktop widget settings apply to the optional separate desktop.
5. Choose **Exit taskbar** from Settings or the chevron on any bar to restore the regular taskbars. Apps stay open. The optional **Preview separate desktop** action lives under **Windows shell**.

Click Start on any display to search there. The Windows key and KeyWiz shortcuts open panels on the primary display. Each bar lists all open apps. Pins and personalization follow you across displays. Connecting a display or changing the Windows taskbar setting updates the bars automatically. One ShellWiz process draws each additional bar.

## Features

### Settings window

#### System controls

- **Mouse**, **Keyboard** and **Accessibility** include pointer speed, the primary button, wheel behavior, repeat timing, text cursor width, animation and notification timing. **Power & sleep** offers display and sleep timeouts and power modes where Windows supports them. Review a page, then choose **Apply changes**. ShellWiz reads the result back. Leaving the window without applying discards pending edits.
- **Display** shows the monitor layout and scaling. Select a display, resolution and refresh rate. **Preview mode** tests a temporary mode before saving. Choose **Keep changes** within 15 seconds or the preview worker requests the previous mode. A hardware or driver change may prevent recovery.
- **Network** shows adapter status, IP addresses, gateways and link speeds. Choose **Show nearby networks** to request Wi-Fi discovery. Windows may ask for location permission. Connect with a saved Windows profile or confirm a disconnect. Joining a new network, granting location access or enabling a disabled radio uses Windows. [Wi-Fi permission details](https://learn.microsoft.com/windows/win32/nativewifi/wi-fi-access-location-changes)
- **Audio mixer** adjusts master and per-session volume and mute immediately. Select the playback device to **mix**. This leaves the system default and app routing unchanged. One app may have several sessions.
- **Apps**, **Printers**, **Updates**, **Bluetooth**, **Language & region** and **Accounts** are settings pages of their own. Some steps still open the matching Windows page. [What each one does](docs/windows.md)
- **Storage** shows free space and opens local drives in FileWiz. **About this PC** lists hardware and Windows details. **Windows settings** links to system pages such as Bluetooth, accounts, privacy and Windows Update that still require Windows.

#### Themes and settings

Right-click Start or press **Ctrl+Alt+I** with the default KeyWiz shortcuts. Settings has its own resizable window and taskbar entry. Switch apps or open another taskbar panel without losing your place. Close the window to leave the shell running. Search settings with **Ctrl+F**, use the arrow keys to browse results, and clear the search to see all pages. The [DesignWiz gallery](https://github.com/BatchRouter/DesignWiz) demonstrates the shared controls.

- **Themes** offers Sky, Teal, Mint, Moss, Gold, Amber, Coral and Rose. The first regular launch chooses Sky if this account has no saved preference. Selecting a palette immediately updates ShellWiz. Compatible Wiz apps check for changes about once a second. Choose **Use each app’s original colors** to return to product colors across launches.
- The same page has a light look, a dark one and light by day. High contrast can be added to each. Take a color of your own, or let it follow the desktop picture.
- **Show settings borders** outlines the settings sidebar, groups and Home tiles in compatible Wiz apps. Turn it off for a flat layout. The outlines are on by default.
- Save looks: colors, taskbar, Start and background together. One click changes all of it, and on Linux a look can be sent as a file.
- **Taskbar** controls where apps open from, the Start button and its icon, alignment, search box, pinned apps, height and window names. **Clock** controls the date, seconds, weekday, week number, time format and a second clock for another city. **Desktop** controls the independent desktop wallpaper and widgets. **Shortcuts** opens KeyWiz and provides SearchWiz and snap options where available.
- **Windows shell** shows who owns this taskbar and which sign-in policy Windows has applied. Turn off **Replace Windows taskbar** for compatibility with tools that expect the original bar to stay visible. This choice follows you across displays. Resetting appearance leaves it alone.
- **Icons** switches between Wiz Sunset and Windows defaults. [Wiz Sunset](https://batchrouter.github.io/DesignWiz/#wiz-sunset) uses multicolor vector artwork for recognized apps, files and folders in Start, taskbar groups, search and Wiz desktop shortcuts. It is on by default. Wiz products retain their own marks. ChatGPT, Steam, Discord, Slack, Chrome and other recognized apps have dedicated artwork. Unrecognized apps keep their native artwork on a rounded tile in Sunset mode. Choose Windows defaults to keep the original rendering.
- Wiz apps use multicolor Sunset product icons at the current display scale. ShellWiz requests larger icons from Windows and scales them to the screen's pixel density. An app that only provides small artwork can still look soft. These settings leave Windows resources, other launchers and file associations unchanged. [Download the SVG and Windows ICO pack](https://github.com/BatchRouter/DesignWiz/releases/download/v0.8.0/Wiz-Sunset-0.8.0.zip) to customize shortcuts separately.
- The preference lives in `%LOCALAPPDATA%\ShellWiz\theme.txt`. This feature uses the shared [CoreWiz](https://github.com/BatchRouter/CoreWiz) 0.2 theme API. Older apps need an update to follow ShellWiz. Logos and status warnings keep their identifying colors. Windows and third-party applications keep their own colors.

### Window styling on Windows

Run `ShellWiz.exe --window-style` to try the preview without starting a taskbar or changing sign-in. On the current Windows desktop, open **Settings → Appearance → Window styling**. Outlines and title bars are off by default. You can enable either, exclude apps by executable name, or reset both options to off. Choices are saved in `%LOCALAPPDATA%\ShellWiz\window-chrome.json`.

ShellWiz draws click-through overlays over standard Windows frames. The original window handles dragging, sizing, snapping and caption buttons. Outlines follow focus and disappear when maximized. Custom headers, elevated processes, packaged apps, dialogs, always-on-top windows and uncertain button layouts are skipped. Windows high contrast pauses styling. You may see the original caption while moving or resizing a window.

Closing the standalone preview removes its overlays. If the taskbar is also running, turn both options off to stop styling there. Developers can run `ShellWiz.exe --verify-chrome` to check standard and custom frames on an isolated desktop.

### Setup

Setup installs ShellWiz, FileWiz and KeyWiz into `%LOCALAPPDATA%\Programs\ShellWiz` and creates Start menu shortcuts under ShellWiz. Keep the four EXEs, README and notices together in the extracted folder. Setup needs no administrator privileges. **Start when I sign in** is off until you choose it. It leaves the Windows sign-in alone. Close running Wiz programs before updating them. Setup asks you to close one that is still running. Setup refuses to replace files it cannot match to the previous install.

To remove ShellWiz, FileWiz and KeyWiz, use the list of installed apps in Windows, or **Remove** in Setup. ShellWiz closes, the Windows taskbar comes back and nothing starts at sign-in any more. Your settings and downloaded tools stay. A file you changed stays too, and Setup names it.

Optional downloads start unchecked. Setup asks GitHub for each selected BatchRouter project's latest stable Windows x64 ZIP. It checks the size and published SHA-256 digest and stages files under `Tools\<product>\<version>`. Existing standalone installations stay in place. The digest checks the download against release metadata. These local builds are unsigned. Restart ShellWiz to discover downloaded desktop apps. Find command-line tools in the install folder. Select [TaskWiz](https://github.com/BatchRouter/TaskWiz) in Setup to add the desktop task manager. Its terminal command is `twz`. The shortcuts panel falls back to Windows Task Manager when TaskWiz is unavailable.

Setup can open the desktop in the installed versions of ApiWiz, BenchWiz, CopyWiz, DiskWiz, GrepWiz, HashWiz, McpWiz, SearchWiz, SpaceWiz, WatchWiz and ZipWiz. Earlier terminal-only releases can still be installed and accessed from their install folders.

#### Running apps

- Hover over an app with several windows to see live previews. Move onto a card to keep the panel open. Click a preview to switch to it, click its **×** for a normal close, or right-click it for that window’s menu. Large groups have page controls. Windows that cannot supply a preview still show a title and icon.
- Right-click a running app for **Switch to**, **Minimize**, **Maximize** or **Restore**, **Close window** and **End task**. For groups, choose a specific window or use **Close all windows** to send each original window a normal close request. New windows opened after the menu appeared are excluded.
- **End task** asks for confirmation and shows the process ID. It force-stops the selected process and can lose unsaved work in **all windows sharing that process**. It does not kill a process tree or every process with the same name. ShellWiz refuses protected targets, shared Windows hosts, other accounts and elevated apps.
- **New window**, **Open file location** and **Pin to taskbar** are available when ShellWiz can resolve the app. Some apps reuse their existing window. The taskbar starts with the first six app pins from Start. After your first taskbar pin change, its list is independent and syncs across displays. **Restore pins** returns both lists to their defaults.
- App-specific Windows Jump Lists, such as a browser’s recently closed tabs, are not available in this preview.

#### Right side of the taskbar

- Click the **up arrow** beside Network. **Tray apps** shows live Windows notification icons. Hover for the full tooltip, click for the default action or right-click for the app's menu. Icons refresh every five seconds while this view is open. ShellWiz uses Explorer's local artwork when it can match the icon and a Wiz icon or initial otherwise.
- Select **Services** to see active Windows services visible to this account, including services with no tray icon. Search by display name, service name or exact process ID. This view refreshes automatically and is read-only. You can also use **Refresh** in either view.
- Right-click the arrow or choose **Desktop shortcuts** to open FileWiz, Task Manager or Settings, or leave the desktop. In a preview window this last command closes the preview.
- If an app or its menu is missing, choose **Windows tray** on the shared desktop. Expand Windows' hidden icons once and reopen the ShellWiz arrow. The list depends on what Explorer makes available through UI Automation. **Services** also works without Explorer.
- Click an app with several windows to choose a window by title. Use the up and down arrows and Enter to switch, or Escape to cancel. Ctrl+click the app to cycle directly. A single-window button still toggles minimize and restore.
- Hover over the status icons to see connection and audio details. On the shared taskbar, scroll over the speaker to change volume without changing mute. Click the network icon for **Network** or the speaker for **Audio mixer**. Right-click either for **Quick settings**.
- Click the clock to browse dates. Use the arrow keys to move between days, Page Up and Page Down to change months, and **Today** or Home to return to today.
- Click the narrow strip at the right edge to show the desktop. Click again to restore the windows ShellWiz minimized. Windows you already minimized stay minimized.
- Click the bell on the shared desktop to request [Windows Notification Center](https://support.microsoft.com/en-us/accessibility/windows/keyboard-shortcuts-in-windows) through Win+N. Windows delivers app notifications and handles Do not disturb. Choose **Windows tray** from the chevron and move to the original notification icons. ShellWiz yields while you interact with the tray and returns when you leave it.
- In the independent desktop and preview, the bell opens recent ShellWiz messages. Clear one or all. Messages are held in memory during the session. These modes lack a general Windows toast or third-party tray icon host.

#### Snap and switch

On the current desktop, use [Windows Snap](https://support.microsoft.com/en-us/windows/experience/snap-your-windows) by dragging to the top or edges, hovering over Maximize, pressing Win+Z or using Win+Arrow. Alt+Tab remains under Windows control. The shared launch starts a small guard to request that Windows skip the follow-up offer to fill the rest of the layout. It changes only the current user's `Explorer\Advanced\SnapAssist` value to zero and broadcasts a settings update. It restores the prior value or absence on exit, sign-out and shutdown if the temporary value is still present. It leaves detected user changes alone. The Windows build may cache that preference. **Snap settings** opens Multitasking where the suggestion checkbox can be checked directly. Run `ShellWiz.exe --keep-snap-assist` to skip this change. If both processes are killed, ShellWiz puts the value back the next time it starts.

Use **Desktop shortcuts → Snap layouts** or **Ctrl+Alt+Z** for the Wiz picker. Select a region with the mouse or arrows and Enter. Escape dismisses it. ShellWiz uses the active eligible application and remembers the recent app while you use the taskbar. The independent desktop adds a top-edge picker while dragging a resizable window. The Wiz picker places one window at a time and never offers another app.

#### KeyWiz

The shared taskbar listens for the Windows key on the current desktop while ShellWiz is running. It treats a tap by itself as Start. Windows combinations such as **Win+E**, **Win+L** and **Win+Arrow** remain available. No typed text is stored or sent. Exit ShellWiz to restore the usual Windows key behavior, or launch `ShellWiz.exe --native-start` to leave the key with Explorer. The keys-only background process never takes over this key.

A separate ShellWiz listener handles bare taps and uses **Win+F23** to give Wiz Start keyboard focus. If that shortcut is taken, Windows keeps the key and **Ctrl+Alt+Space** remains the default way to open Wiz Start. The listener leaves key handling to the classic Remote Desktop client while its session window has focus.

Open **KeyWiz.exe**, or choose **KeyWiz** from Desktop shortcuts. Use **Ctrl+F** to filter by action or key combination. Choose a modifier combination and a key, or choose Unassigned. Save to apply changes. ShellWiz rereads settings every second. Review registration status when another app has claimed a combination. These are additional Wiz shortcuts. Windows retains its own shortcuts, including Alt+Tab, Win+E, Win+D and Win+N on the current desktop.

| Action | Default shortcut |
| --- | --- |
| Wiz Start | Ctrl+Alt+Space, with W or J as fallback |
| FileWiz, Show desktop, Settings | Ctrl+Alt+F, D, I respectively |
| Notifications, Task Manager, KeyWiz | Ctrl+Alt+N, T, K respectively |
| Snap layouts | Ctrl+Alt+Z |
| Snap left or right | Ctrl+Alt+Shift+Left or Right |
| Maximize or restore | Ctrl+Alt+Shift+Up or Down |

**Keep shortcuts available when ShellWiz is closed** opts into a background ShellWiz hotkey process for the current login. It keeps the Windows taskbar visible until you call a Wiz panel. Uncheck and save to stop it. Keep ShellWiz.exe beside KeyWiz.exe. The editor runs independently and stores settings in `%LOCALAPPDATA%\KeyWiz\shortcuts.json`. It does not register a startup task.

#### Search

Matching works locally across Start menu shortcuts, registered package entries, open window titles and familiar folders. The launcher understands initials such as `vsc` and small typos such as `sapcewiz`. It also finds settings pages and actions such as mute or snap, and answers sums, unit conversions and questions such as `9:00 in Tokyo`. Searching for File Explorer opens FileWiz. The managed SearchWiz download or a working installation at `%LOCALAPPDATA%\Programs\SearchWiz\srw.exe` adds file results from the existing index. No new drive scan is started. Queries of two characters or more wait 100 ms for typing to settle. ShellWiz discards outdated results, keeps up to 12 hits per query, and caches recent hits in memory for 15 seconds.

Press the right arrow key or right-click a result to open its folder, pin it or copy its path. Type `>` and a program with its arguments to start it, also in a terminal. Nothing is given to a shell. Type `kill` and a name to end a program with a window. It asks first and leaves out parts of the system.

The taskbar Start tooltip shows the available launcher shortcut. The preferred combination is Ctrl+Alt+Space, with Ctrl+Alt+W and Ctrl+Alt+J as alternatives. The independent desktop also tries Win, Win+E, Win+D, Win+S, Win+I, Win+R and Ctrl+Esc. Windows can reserve these. Win+I opens ShellWiz Settings, and Win+R opens search. This build has no command-line Run dialog.

### FileWiz

Run **FileWiz.exe** on either desktop, optionally with a folder path. Open a folder from ShellWiz to use the same browser. FileWiz supports tabbed browsing, local folders and drives, typed addresses, a filter for the current folder, sortable details, selection and Windows file operations.

| Action | Keys |
| --- | --- |
| New window, new tab, close tab, switch tabs | Ctrl+N, Ctrl+T, Ctrl+W, Ctrl+Tab |
| Toggle file preview | Alt+P |
| Back, forward, parent folder | Alt+Left, Alt+Right, Alt+Up |
| Edit location, filter, refresh | Ctrl+L, Ctrl+F, F5 |
| Select all, open, properties | Ctrl+A, Enter, Alt+Enter |
| New folder, rename | Ctrl+Shift+N, F2 |
| Copy, cut, paste | Ctrl+C, Ctrl+X, Ctrl+V |
| Ask to recycle the selection | Delete |

Pin folders you use frequently in the sidebar. Use View to switch to compact rows, include hidden items or open the preview pane. Local text and PNG or JPEG files can be previewed without launching a separate viewer. Previews have size limits.

File operations affect real files. Try a scratch folder first. Native Windows handlers manage conflicts. A cancelled operation can leave some items already processed. Recycle requires confirmation and is restricted to regular items on local fixed drives. FileWiz requests [Windows recycling](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-setoperationflags) and rejects a direct delete in the operation callback. Its Recycle Bin path has not been tested end to end. Clipboard transfers support physical paths. Dropping files onto the window asks before copying them into the current folder. A listing stops after 6,000 visible entries or 24,000 examined items. FileWiz reports incomplete listings. Filtering and sorting operate on those listed items. FileWiz watches the active local folder for changes. F5 refreshes manually, including on network shares.

### How the shell works

| Launch mode | Behavior |
| --- | --- |
| `--window-style` | Opens the standalone window styling preview on Windows. |
| ShellWiz.exe with Explorer running, or `--current` | Replaces the Windows taskbar on each enabled display and keeps your apps open. |
| `--overlay` | Keeps the Windows bars visible beneath ShellWiz for this run. |
| `--session` | Starts a separate Win32 desktop. Use Ctrl+Alt+F11 or Return to Windows to come back. Save work and close Wiz windows before leaving. Run `--session` again to reach applications left there. Some apps reuse their original Windows instance. |
| ShellWiz.exe on an empty default desktop, or `--desktop` | Starts the standalone controller if the default desktop has no shell. The controller owns Ctrl+Alt+F11 and the process handles for the taskbar and wallpaper. It attempts to restore Explorer on exit unless Windows is shutting down. |
| `--preview` | Opens the design in an ordinary window. Click Start in the preview. It leaves global Start shortcuts available to other apps. |
| `--bar` | Optional experimental appbar on the existing desktop. It may temporarily adjust the available work area. |

The [offline `.ewz` preview](https://github.com/BatchRouter/ShellWiz/releases/download/v0.1.22/ShellWiz-Setup.ewz) opens `ShellWiz-Preview.exe` without arguments. It displays ShellWiz in its own window without attaching to the Windows desktop, registering system-wide shortcuts or saving ShellWiz preferences.

In the independent modes the desktop is a background window, registered with Windows as the desktop shell window. The taskbar is an independent native window with a hit region shaped around its visible controls. FileWiz and launched applications have their own windows. Windows still handles drawing, focus, window positioning, input and process isolation. The standalone host checks that the registered window belongs to its own wallpaper process.

#### Which parts of Windows are replaced?

On the current desktop, Explorer remains the shell. Its taskbar windows are hidden, including secondary ones. ShellWiz owns the visible taskbar and handles a tap of the Windows key. Explorer continues to provide the desktop, native notifications, system tray and work area. Each bar has a separate guard that checks the Windows shell process, taskbar class and display before it hides a visible bar. If ShellWiz exits, crashes or stops sending updates, the guard restores that bar. It leaves unrelated windows and already hidden bars alone. If both ShellWiz and its guard are forcibly ended together, the bar stays hidden. Open ShellWiz again and choose **Exit taskbar**, or sign out and back in.

#### Try ShellWiz in place of Explorer at sign-in

This is experimental. The standalone controller is tested on a disposable Windows desktop. A real account sign-in remains untested. Keep a second working administrator account. Use a separate local test account on a supported Windows edition such as Windows 11 Pro. Setup never changes sign-in or startup.

1. In the **test account**, install with ShellWizSetup.exe. Open ShellWiz, then **Settings → Windows shell**. Choose **Copy installed path**. The app checks the Setup record and installed executable first. Keep the quoted path intact. Do not use a portable folder or a path belonging to another account.
2. As an administrator open `mmc.exe`. Choose **File → Add/Remove Snap-in → Group Policy Object Editor → Add → Browse → Users**. Select **only the test account** and finish. Avoid the computer-wide policy. If another custom interface is managed, leave it in place.
3. Under **User Configuration → Administrative Templates → System**, open [Custom User Interface](https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-winlogon#customshell). Choose **Enabled** and paste the copied executable path. The default launch starts the standalone shell when the desktop has no shell. Wait for user policy to apply and **Refresh status** in the test account before signing out and in.
4. **Return to Windows** or **Ctrl+Alt+F11** exits the standalone shell and attempts to start Explorer for this session. On a blank desktop press **Ctrl+Alt+Del → Task Manager → Run new task** and run `explorer.exe`.
5. To restore normal sign-in, set the same account’s **Custom User Interface** to **Not Configured**. Wait for the policy to clear and verify a normal sign-in before updating, moving or removing ShellWiz. Setup blocks updates while it detects that its executable is the applied shell.

Standalone mode uses the Windows multi-display preference and defaults to all displays when that preference is absent. With no Explorer work area, the bars yield to applications covering their lower edges and reappear at each monitor’s bottom edge. This avoids changing the work area on other desktops.

The registration path uses the undocumented User32 export `SetShellWindow` and checks [GetShellWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getshellwindow). Windows updates may change availability. The launcher declines to take over an occupied desktop.

#### Prototype boundaries

See the [Explorer replacement checklist](docs/explorer-readiness.md) for the sign-in, recovery and compatibility checks still needed.

- The shared taskbar can appear on multiple displays. Fullscreen apps hide the bar on the display they cover. Move to that display’s bottom edge to reveal it. The separate experimental desktop still has one primary taskbar and a background covering the virtual display area.
- The shared taskbar relies on Explorer for Windows notifications, tray apps and standard shortcuts. Jump lists, a standalone tray host, native task view, shell extensions and full Explorer compatibility are unfinished. Some Windows shortcuts, startup integrations and brokered apps can behave differently without Explorer.
- FileWiz has no full Explorer namespace, archive browsing, cloud status overlays, thumbnail gallery or full Explorer context menu. Windows still owns file associations and system file dialogs.
- ShellWiz has previews for Windows and Linux x64. macOS is planned. See [ShellWiz on Linux and macOS](docs/linux.md). The Linux preview also takes screenshots, keeps one floating on the screen and picks colors.

## Research and benchmarks

The [Explorer readiness checklist](docs/explorer-readiness.md) covers crash recovery, sign-in and notification handling. Use a disposable Windows account for these checks. A successful launch alone cannot establish that the shell is ready for daily use.

### Start button artwork

Under **Settings → Taskbar → Start button**, choose **Spark**, **Tiles** or **Wiz**. Spark uses four adjoining curves. Its transparent edge follows the outline through each tip at every taskbar size. Your current choice carries over after an update.

### File and folder menus

ShellWiz uses [ContextWiz 0.2.3](https://github.com/BatchRouter/ContextWiz/releases/tag/v0.2.3). Menu shortcuts respect your search and the open command group. Press Space or Enter to activate a row after navigating with the arrow keys. While searching, Space separates words and Enter selects a result. To customize available file actions, save a menu profile in ContextWiz Studio.

Right-click a file or folder in Start search, Recent or pinned items. Pick **Open** or a Start command, or browse the system actions added by installed software. ShellWiz uses [ContextWiz](https://github.com/BatchRouter/ContextWiz) in these menus and on the Linux desktop. Applications, stacks and the Trash keep their own commands.

## Build from source

### Data and builds

ShellWiz stores settings and pins in `%LOCALAPPDATA%\ShellWiz\desktop.json` after a change. FileWiz stores its own favorites and view options in `%LOCALAPPDATA%\FileWiz\settings.json`. Diagnostics go to `%TEMP%\ShellWiz-prototype.log`. There is no background indexing service in ShellWiz.

Use stable Rust on native x64 Windows with a Windows resource compiler. The supported targets are MSVC with Visual Studio C++ tools and the Windows SDK, and GNU with MinGW. Cargo pins the CoreWiz, FileWiz and KeyWiz repositories to specific revisions. No sibling checkouts are required.

From a source checkout, run `cargo build --release --locked --bins` for ShellWiz and its installer. To build the portable bundle including both companions, run `.\scripts\package.ps1` from PowerShell 7. It verifies formatting, Clippy, tests, release builds, x64 packaging, setup staging, KeyWiz, a pre-existing window and both independent desktop paths. It writes the ZIP with a SHA-256 checksum. The native probes use disposable non-input desktops, exercise FileWiz with temporary fixtures and leave the clipboard alone. They expect a source checkout and an interactive Windows session.

For screenshots run `.\dist\ShellWiz.exe --capture`, with optional `--compact` or `--left`. The compact capture showcases Mint. The left layout showcases Rose, Spark and a 12-hour clock. Captures include the taskbar, Start, Settings pages, calendar, Quick settings, sample audio, network, tray app and service panels, notifications and Desktop shortcuts. They use the app renderer and exclude personal window titles and indexed file results. These commands do not change the active desktop. Screenshots are saved locally in the ignored `evidence` folder.

## The Wiz family

ShellWiz is the taskbar, Start menu, desktop and settings. It opens folders with [FileWiz](https://github.com/BatchRouter/FileWiz), copies with [CopyWiz](https://github.com/BatchRouter/CopyWiz) and gets its shortcuts from [KeyWiz](https://github.com/BatchRouter/KeyWiz). Explore the suite on [StartWiz](https://batchrouter.github.io/StartWiz/), read its [DocWiz documentation](https://batchrouter.github.io/DocWiz/), or set up a development workspace with [CoreWiz](https://github.com/BatchRouter/CoreWiz).

## License

ShellWiz uses the [Apache 2.0 license](LICENSE). See [NOTICE](NOTICE) for attribution.

### Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md) for the branch and checks. Use [SECURITY.md](SECURITY.md) for private vulnerability reports.
