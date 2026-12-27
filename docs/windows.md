# Settings pages on Windows

These pages look and read the same as on Linux. Only the part that talks to the system is different. Open one with `ShellWiz.exe --settings <page>`.

| Page | What it does on Windows | What is left to the system's own page |
| --- | --- | --- |
| Apps | Lists installed apps with maker, version, size and date, searches them and starts their uninstaller. Switches startup apps on and off. Shows which app opens what | Choosing default apps |
| Printers | Lists printers, sets the default, pauses, resumes and removes printers and jobs, prints a test page | Adding a printer |
| Updates | Shows what is waiting, when the last search was, the history and whether a restart is needed. Looks for updates when asked | Installing |
| Bluetooth | Switches Bluetooth, lists paired devices, finds and pairs new ones, forgets one. Shows the charge of a connected low energy device that reports it | Connecting and disconnecting, the name and visibility of the computer |
| Language & region | Shows the display language, formats and region with examples | Changing them |

Accounts and Power & sleep are on Windows too:

| Page | What it does on Windows | What is left to the system's own page |
| --- | --- | --- |
| Accounts | Shows your name, picture, kind of account, and the other accounts of this computer | Every change: name, picture, password, sign-in options and new accounts |
| Power & sleep | Sets the screen and sleep times, the power mode, and what the power button and the lid do, plugged in and on battery. Shows the charge and health of the battery and the busiest apps | |

Your picture is read through an interface that Microsoft documents for packaged apps only, so it may stay empty. What the lid and the power button do is stored as numbers that Microsoft names in its headers.

Changes to startup apps for everyone and to printers that need administrator rights ask for permission, one change at a time.

Startup switches are stored the way Task Manager stores them. Microsoft does not document that format.

## Updates of ShellWiz itself

A new version waits in `%LOCALAPPDATA%\ShellWiz\update\<version>`. When the installed taskbar starts, it hands over to the setup program in that folder. Setup puts the new files in place, keeps the ones from before, starts the new version and watches it.

- When the taskbar has drawn something and ran for a minute after it, the version is kept and the files from before are deleted.
- When it crashes three times within a minute, cannot start, or shows nothing for three minutes, the version before comes back and starts. The broken version is not installed again.
- When you sign out before the minute is over, the next start goes on with it.
- When a program of ShellWiz stays open, nothing is replaced, and the next start tries again.

An installed copy looks for a newer release three minutes after it starts and then once a day. It fetches one only when `RELEASE.sig` of that release is a signature of ours for exactly that version and its `SHA256SUMS`, and unpacks it only when the file matches that list. A version that went back is not fetched again. **Settings → Updates → This desktop** turns this off.

There is no key for signing yet. Until there is one, nothing is looked for and the switch is not shown.

If the computer loses power within that first minute and the new version cannot start at all, the one before does not come back by itself. The taskbar of Windows is there then, and running setup again repairs it.

`tests/windows/update.ps1` tries all of this with real programs on a machine of GitHub, as a part of the job "Windows screens".

## Removing it

Setup keeps a copy of itself beside the programs and an entry in the list of apps of Windows (`HKCU`, so for this account only). Removing first asks the taskbar to close, as **Exit taskbar** does, because its guards then bring back the taskbar of Windows and the snap setting. When it does not close within 30 seconds, nothing is removed. Then setup deletes the files that still are the ones it installed, the shortcuts, the entry and the start at sign-in.

## What has been tried

The job "Windows screens" takes pictures of these pages on a test machine of GitHub, in our dark, light and high contrast looks. The machine is in light mode. The job runs by hand. The tests on the same machine read the apps, printers, updates, languages and accounts, and change only registry keys of their own.

Nobody has uninstalled an app, switched a startup app, changed a printer or installed an update through these pages yet. The test machine has no Bluetooth adapter, so only the message for that case has been seen. It has no battery and no lid either, so those rows have not been seen.
