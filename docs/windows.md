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

## What has been tried

The job "Windows screens" takes pictures of these pages on a test machine of GitHub, in our dark, light and high contrast looks. The machine is in light mode. The job runs by hand. The tests on the same machine read the apps, printers, updates, languages and accounts, and change only registry keys of their own.

Nobody has uninstalled an app, switched a startup app, changed a printer or installed an update through these pages yet. The test machine has no Bluetooth adapter, so only the message for that case has been seen. It has no battery and no lid either, so those rows have not been seen.
